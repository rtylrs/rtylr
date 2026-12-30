import { GuideBeside } from '../../../../shared/components/GuideBeside';
import { useTopicAvailable } from '@voxire/guide';
import { useRecruitPermission } from '../../shared/hooks/useRecruitPermission';
import AdminQueryState from '../../shared/components/AdminQueryState';
import React, { useEffect, useState } from 'react';
import { useLocation } from '@tanstack/react-router';
import { cn, EmptyState } from '@voxire/ui';
import { toast } from 'sonner';
import { useTranslation } from 'react-i18next';
import { Mail, Phone, FileText, Inbox, ChevronDown } from 'lucide-react';
import { HelmetContainer } from '@voxire/components';

import {
  useAdminSubmissions,
  useUpdateSubmissionStatus,
  useAdminFormFields,
  fetchResumeURL,
} from '../../shared/hooks/queries/useAdmin';
import type { Submission } from '../../shared/lib/types';

// Exported so the locale suite can assert a label exists for every stage.
// The labels are looked up with a runtime built key, which the key resolution
// guard cannot see, so nothing else would catch a missing one.
export const STATUSES = ['new', 'reviewed', 'interviewing', 'offered', 'hired', 'rejected'];

const PAGE_SIZE = 20;

const SubmissionsAdmin: React.FC = (): React.JSX.Element => {
  const { t } = useTranslation('recruitCommon');
  // A stage value is what the API stores, so it stays as it is and only its
  // label is translated. One helper keeps the filter chips, the dropdown and
  // the confirmation prompt from drifting apart.
  const statusLabel = (status: string): string => t(`recruitAdmin.submissions.status.${status}`);
  const [expandedId, setExpandedId] = useState<number | null>(null);
  const [filter, setFilter] = useState<string>('');
  const [page, setPage] = useState<number>(0);
  const { data, isLoading, isError, refetch } = useAdminSubmissions(
    filter,
    PAGE_SIZE,
    page * PAGE_SIZE
  );
  const showStatusHelp = useTopicAvailable('recruit.submissions.status');
  const showResumeHelp = useTopicAvailable('recruit.submissions.resume');
  const canEdit = useRecruitPermission('recruit:candidates:edit');
  const canReadResume = useRecruitPermission('recruit:candidates:sensitive_view');
  const location = useLocation();
  const update = useUpdateSubmissionStatus();
  const submissions = data?.submissions ?? [];
  const highlightedSubmissionId = new URLSearchParams(location.searchStr ?? '').get('submission');

  useEffect(() => {
    if (!highlightedSubmissionId) return;
    setFilter('');
    setPage(0);
  }, [highlightedSubmissionId]);

  useEffect(() => {
    if (!highlightedSubmissionId || submissions.length === 0) return;
    const el = document.getElementById(`submission-${highlightedSubmissionId}`);
    el?.scrollIntoView?.({ block: 'nearest' });
  }, [highlightedSubmissionId, submissions]);

  const handleFilterChange = (newFilter: string) => {
    setExpandedId(null);
    setFilter(newFilter);
    setPage(0);
  };

  if (isError) return <AdminQueryState retry={() => void refetch()} />;

  return (
    <>
      <HelmetContainer title={t('recruitAdmin.submissions.metaTitle')} />
      <div className="px-4 py-6 sm:px-10 sm:py-8">
        <GuideBeside guide="recruit.submissions" className="gap-4 pe-5 min-h-11">
          <h1 className="text-2xl font-semibold tracking-tight">
            {t('recruitAdmin.submissions.heading')}
          </h1>
        </GuideBeside>
        <p className="mt-1 text-sm text-[var(--dash-text-muted)]">
          {t('recruitAdmin.submissions.applicationCount', { count: submissions.length })}
          {filter && ` ${t('recruitAdmin.submissions.inFilter', { stage: statusLabel(filter) })}`}
        </p>

        <div className="mt-6 flex flex-wrap items-center gap-2 text-sm">
          <FilterChip active={filter === ''} onClick={() => handleFilterChange('')}>
            {t('recruitAdmin.submissions.all')}
          </FilterChip>
          {STATUSES.map((s) => (
            <FilterChip key={s} active={filter === s} onClick={() => handleFilterChange(s)}>
              {statusLabel(s)}
            </FilterChip>
          ))}
        </div>

        <div
          className="mt-6 overflow-hidden rounded-lg border"
          style={{
            borderColor: 'var(--recruit-admin-border)',
            background: 'var(--recruit-admin-surface)',
          }}
        >
          {isLoading ? (
            <div className="p-10 text-center text-sm text-[var(--dash-text-muted)]">
              {t('recruitAdmin.submissions.loading')}
            </div>
          ) : submissions.length === 0 ? (
            <EmptyState
              icon={Inbox}
              title={
                filter
                  ? t('recruitCommon.emptyStates.submissionsNoneFiltered')
                  : t('recruitCommon.emptyStates.submissionsNone')
              }
              action={
                filter
                  ? {
                      label: t('recruitCommon.emptyStates.clearFilter'),
                      onClick: () => handleFilterChange(''),
                    }
                  : { label: t('recruitCommon.emptyStates.refresh'), onClick: () => void refetch() }
              }
            />
          ) : (
            <>
              <div className="flex flex-wrap items-center gap-3 empty:hidden">
                {showResumeHelp &&
                  canReadResume &&
                  submissions.some((submission) => submission.resumeUrl) && (
                    <GuideBeside
                      guide="recruit.submissions.resume"
                      className="min-h-11 gap-4 px-4 text-sm"
                    >
                      <span>{t('recruitAdmin.submissions.resume')}</span>
                    </GuideBeside>
                  )}
                {showStatusHelp && canEdit && (
                  <GuideBeside
                    guide="recruit.submissions.status"
                    className="min-h-11 gap-4 px-4 text-sm"
                  >
                    <span>{t('recruitAdmin.submissions.colStatus')}</span>
                  </GuideBeside>
                )}
              </div>
              <ul className="divide-y" style={{ borderColor: 'var(--recruit-admin-border)' }}>
                {submissions.map((s) => (
                  <li
                    key={s.id}
                    onClick={(event) => {
                      if (!(event.target instanceof Element)) return;
                      if (event.target.closest('a, button, select, [role="region"]')) return;
                      if (window.getSelection()?.toString()) return;
                      setExpandedId(expandedId === s.id ? null : s.id);
                    }}
                    id={`submission-${s.id}`}
                    className={cn(
                      'flex flex-col items-start gap-3 px-6 py-5 transition sm:flex-row sm:gap-6 hover:bg-[var(--dash-hover)]',
                      highlightedSubmissionId === String(s.id) &&
                        'bg-[var(--dash-hover)] ring-1 ring-inset ring-[var(--app-recruit)]'
                    )}
                  >
                    <div className="w-full min-w-0 [overflow-wrap:anywhere] sm:flex-1">
                      <div className="flex flex-wrap items-baseline gap-x-3">
                        <button
                          type="button"
                          className="inline-flex items-center gap-1 text-start font-semibold hover:underline"
                          aria-expanded={expandedId === s.id}
                          aria-controls={`application-${s.id}`}
                          onClick={() => setExpandedId(expandedId === s.id ? null : s.id)}
                        >
                          {s.candidateName}
                          <ChevronDown
                            aria-hidden="true"
                            className={cn('h-4 w-4 shrink-0', expandedId === s.id && 'rotate-180')}
                          />
                        </button>
                        <div className="text-xs text-[var(--dash-text-dim)]">
                          {new Date(s.createdAt).toLocaleDateString()}
                        </div>
                      </div>
                      <div className="mt-0.5 text-sm text-[var(--dash-text-muted)]">
                        Applied for{' '}
                        <span className="text-[var(--dash-text)]">{s.careerTitle || '-'}</span>
                      </div>
                      <div className="mt-3 flex flex-wrap items-center gap-x-4 gap-y-1 text-xs text-[var(--dash-text-muted)]">
                        {s.email && (
                          <a
                            href={`mailto:${s.email}`}
                            className="inline-flex max-w-full items-center gap-1 hover:text-[var(--dash-text)]"
                          >
                            <Mail className="h-3 w-3 shrink-0" />
                            {s.email}
                          </a>
                        )}
                        {s.phone && (
                          <span className="inline-flex items-center gap-1">
                            <Phone className="h-3 w-3" />
                            {s.phone}
                          </span>
                        )}
                        {canReadResume && s.resumeUrl ? (
                          <button
                            type="button"
                            onClick={async () => {
                              try {
                                const url = await fetchResumeURL(s.id);
                                const parsed = new URL(url);
                                if (parsed.protocol !== 'http:' && parsed.protocol !== 'https:') {
                                  toast.error(t('recruitAdmin.submissions.invalidResumeScheme'));
                                  return;
                                }
                                window.open(url, '_blank', 'noopener,noreferrer');
                              } catch {
                                toast.error(t('recruitAdmin.submissions.openFailed'));
                              }
                            }}
                            className="inline-flex items-center gap-1 hover:text-[var(--dash-text)]"
                          >
                            <FileText className="h-3 w-3" />
                            {t('recruitAdmin.submissions.resume')}
                          </button>
                        ) : (
                          <span className="inline-flex items-center gap-1">
                            <FileText className="h-3 w-3" />
                            {canReadResume
                              ? t('recruitAdmin.submissions.noResume')
                              : t('recruitAdmin.submissions.resumeRestricted')}
                          </span>
                        )}
                      </div>
                      {s.coverLetter && expandedId !== s.id && (
                        <p className="mt-3 line-clamp-3 text-sm text-[var(--dash-text-muted)]">
                          {s.coverLetter}
                        </p>
                      )}
                      <div
                        id={`application-${s.id}`}
                        role="region"
                        aria-label={s.candidateName}
                        hidden={expandedId !== s.id}
                        className="mt-4 space-y-2 border-t pt-3 text-sm [overflow-wrap:anywhere]"
                      >
                        {expandedId === s.id && (
                          <>
                            <time dateTime={s.createdAt}>
                              {new Date(s.createdAt).toLocaleString()}
                            </time>
                            <h3 className="font-semibold">{t('recruitCommon.coverLetter')}</h3>
                            <p className="whitespace-pre-wrap">{s.coverLetter || '—'}</p>
                            <CustomAnswers submission={s} />
                          </>
                        )}
                      </div>
                    </div>

                    <select
                      disabled={!canEdit || update.isPending}
                      aria-label={t('recruitAdmin.submissions.colStatus')}
                      value={s.status}
                      onChange={(e) => {
                        const newStatus = e.target.value;
                        if (s.status === 'hired' && newStatus !== 'hired') {
                          toast.warning(
                            t('recruitAdmin.submissions.confirmUnhire', {
                              name: s.candidateName,
                              from: statusLabel('hired'),
                              to: statusLabel(newStatus),
                            }),
                            {
                              action: {
                                label: t('recruitAdmin.submissions.confirm'),
                                onClick: () =>
                                  update.mutate(
                                    { id: s.id, status: newStatus },
                                    {
                                      onSuccess: () =>
                                        toast.success(t('recruitAdmin.submissions.statusUpdated')),
                                      onError: () =>
                                        toast.error(t('recruitAdmin.submissions.statusFailed')),
                                    }
                                  ),
                              },
                            }
                          );
                          return;
                        }
                        update.mutate(
                          { id: s.id, status: newStatus },
                          {
                            onSuccess: () =>
                              toast.success(t('recruitAdmin.submissions.statusUpdated')),
                            onError: () => toast.error(t('recruitAdmin.submissions.statusFailed')),
                          }
                        );
                      }}
                      className="rounded-md border bg-[var(--dash-hover)] px-3 py-1.5 text-sm focus-visible:outline-2 focus-visible:outline-offset-2 focus-visible:outline-[var(--dash-text)]"
                      style={{ borderColor: 'var(--recruit-admin-border-strong)' }}
                    >
                      {STATUSES.map((opt) => (
                        <option key={opt} value={opt}>
                          {statusLabel(opt)}
                        </option>
                      ))}
                    </select>
                  </li>
                ))}
              </ul>
              {submissions.length > 0 && (
                <div
                  className="flex items-center justify-between border-t px-6 py-3 text-xs text-[var(--dash-text-muted)]"
                  style={{ borderColor: 'var(--recruit-admin-border)' }}
                >
                  <span>{t('recruitAdmin.submissions.page', { page: page + 1 })}</span>
                  <div className="flex gap-2">
                    <button
                      type="button"
                      disabled={page === 0}
                      onClick={() => setPage((p) => Math.max(0, p - 1))}
                      className="rounded border px-3 py-1 text-xs text-[var(--dash-text)] hover:bg-[var(--dash-hover)] disabled:opacity-40"
                      style={{ borderColor: 'var(--recruit-admin-border)' }}
                    >
                      {t('recruitAdmin.submissions.previous')}
                    </button>
                    <button
                      type="button"
                      disabled={submissions.length < PAGE_SIZE}
                      onClick={() => setPage((p) => p + 1)}
                      className="rounded border px-3 py-1 text-xs text-[var(--dash-text)] hover:bg-[var(--dash-hover)] disabled:opacity-40"
                      style={{ borderColor: 'var(--recruit-admin-border)' }}
                    >
                      {t('recruitAdmin.submissions.next')}
                    </button>
                  </div>
                </div>
              )}
            </>
          )}
        </div>
      </div>
    </>
  );
};

/**
 * CustomAnswers renders a submission's per-role custom field answers.
 * Fetches the field definitions for this career to label each answer;
 * TanStack Query dedupes the same career_id across all rows on the
 * page so a batch of submissions for the same role fires one fetch.
 */
const CustomAnswers: React.FC<{ submission: Submission }> = ({ submission }) => {
  const { data } = useAdminFormFields(submission.careerId);
  if (!submission.answersJson) return null;

  let parsed: Record<string, string | string[]> = {};
  try {
    const raw = JSON.parse(submission.answersJson);
    if (raw && typeof raw === 'object') parsed = raw as Record<string, string | string[]>;
  } catch {
    return null;
  }
  const ids = Object.keys(parsed);
  if (ids.length === 0) return null;

  const fields = data?.fields ?? [];
  const byId = new Map(fields.map((f) => [String(f.id), f]));

  return (
    <div
      className="mt-3 space-y-1.5 rounded-md border p-3"
      style={{ borderColor: 'var(--recruit-admin-border)', background: 'rgba(255,255,255,0.02)' }}
    >
      {ids.map((id) => {
        const field = byId.get(id);
        const value = parsed[id];
        const display = Array.isArray(value)
          ? value.join(', ')
          : value === '1'
            ? 'Yes'
            : String(value);
        return (
          <div key={id} className="flex flex-col gap-2 text-xs sm:flex-row">
            <span className="min-w-[140px] text-[var(--dash-text-dim)]">
              {field?.label ?? `Question ${id}`}
            </span>
            <span className="text-[var(--dash-text)]/80">{display || '-'}</span>
          </div>
        );
      })}
    </div>
  );
};

const FilterChip: React.FC<{
  active: boolean;
  onClick: () => void;
  children: React.ReactNode;
}> = ({ active, onClick, children }) => (
  <button
    type="button"
    onClick={onClick}
    className={cn(
      'inline-flex min-h-[44px] items-center rounded-full px-4 py-2 text-xs font-medium transition',
      active
        ? 'bg-[var(--dash-hover)] text-[var(--dash-text)]'
        : 'border border-[var(--dash-border)] text-[var(--dash-text-muted)] hover:bg-[var(--dash-hover)]'
    )}
  >
    {children}
  </button>
);

export default SubmissionsAdmin;
