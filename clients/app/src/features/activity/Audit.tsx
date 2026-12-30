import { GuideBeside } from '../../shared/components/GuideBeside';
import { PageHeader } from '../../shared/components/dash/PageHeader';
import React, { useMemo, useState } from 'react';
import { HelmetContainer } from '@voxire/components';
import { useTranslation } from 'react-i18next';
import { ScrollText, Download, Search, ChevronLeft, ChevronRight } from 'lucide-react';
import { EmptyState } from '../../shared/components/dash/EmptyState';
import { Button, Input } from '../../shared/components/ui';
import { ActivityEntryRow, SkeletonList } from '../../shared/components/dash';
import { ActivityTabs } from './ActivityTabs';
import { useAuditLog } from '../../shared/hooks/queries/useActivity';
import { toast } from 'sonner';

const PAGE_SIZE = 50;

const Audit: React.FC = () => {
  const { t } = useTranslation();
  const [page, setPage] = useState(1);
  const { data, isLoading, isError, isFetching, refetch } = useAuditLog({
    page,
    pageSize: PAGE_SIZE,
  });
  const [query, setQuery] = useState('');
  const [severity, setSeverity] = useState<'all' | 'info' | 'warning' | 'critical'>('all');
  const isFiltering = query.trim() !== '' || severity !== 'all';

  const entries = useMemo(() => data?.entries ?? [], [data]);
  const total = data?.total ?? 0;
  const totalPages = Math.max(1, Math.ceil(total / PAGE_SIZE));
  const rangeStart = total === 0 ? 0 : (page - 1) * PAGE_SIZE + 1;
  const rangeEnd = Math.min(page * PAGE_SIZE, total);

  // Search + severity refine the current page; pagination is server-side,
  // so changing either resets to the first page.
  const filtered = useMemo(() => {
    return entries.filter((e) => {
      const matchesQuery =
        !query.trim() ||
        e.actor.toLowerCase().includes(query.toLowerCase()) ||
        e.action.toLowerCase().includes(query.toLowerCase()) ||
        e.target.toLowerCase().includes(query.toLowerCase());
      const matchesSeverity = severity === 'all' || e.severity === severity;
      return matchesQuery && matchesSeverity;
    });
  }, [entries, query, severity]);

  const exportCsv = () => {
    const rows = [
      ['id', 'actor', 'action', 'target', 'app', 'severity', 'created_at'],
      ...filtered.map((e) => [
        e.id,
        e.actor,
        e.action,
        e.target,
        e.app,
        e.severity ?? '',
        e.createdAt,
      ]),
    ];
    const csv = rows
      .map((r) => r.map((c) => `"${String(c).replace(/"/g, '""')}"`).join(','))
      .join('\n');
    const blob = new Blob([csv], { type: 'text/csv' });
    const url = URL.createObjectURL(blob);
    const a = document.createElement('a');
    a.href = url;
    a.download = `rtylr-audit-page-${page}-${Date.now()}.csv`;
    a.click();
    URL.revokeObjectURL(url);
    toast.success(t('activity.audit.exported', { page, shown: filtered.length }));
  };

  return (
    <>
      <HelmetContainer title={`${t('common.nav.auditLog')} · rtylr`} />
      <div className="portal-management-page space-y-5 max-w-5xl">
        <PageHeader
          guide="hub.audit"
          title={t('common.nav.auditLog')}
          description={t('common.management.auditDescription')}
          actions={
            <GuideBeside guide="hub.audit.export" className="gap-4 pe-3.5">
              <Button variant="outline" onClick={exportCsv}>
                <Download />
                {t('common.management.exportCsvPage', { page })}
              </Button>
            </GuideBeside>
          }
        />
        <ActivityTabs current="/audit" />

        <div className="flex items-center gap-3 flex-wrap">
          <div className="relative min-w-0 w-full sm:flex-1 sm:max-w-sm">
            <Search
              size={14}
              className="absolute start-3 top-1/2 -translate-y-1/2 pointer-events-none"
              style={{ color: 'var(--dash-text-dim)' }}
            />
            <Input
              value={query}
              onChange={(e) => {
                setQuery(e.target.value);
                setPage(1);
              }}
              aria-label={t('activity.audit.search')}
              placeholder={t('activity.audit.search')}
              className="ps-9"
            />
          </div>
          <div className="flex flex-wrap items-center gap-1">
            {(['all', 'info', 'warning', 'critical'] as const).map((s) => (
              <button
                type="button"
                key={s}
                aria-pressed={severity === s}
                onClick={() => {
                  setSeverity(s);
                  setPage(1);
                }}
                className="max-sm:min-h-11 px-2.5 py-1 rounded-md text-[11px] font-semibold uppercase tracking-wider transition-colors"
                style={{
                  background: severity === s ? 'rgba(239,68,68,0.15)' : 'var(--dash-hover)',
                  color: severity === s ? '#ef4444' : 'var(--dash-text-muted)',
                  border:
                    severity === s
                      ? '1px solid rgba(239,68,68,0.3)'
                      : '1px solid var(--dash-border)',
                }}
              >
                {t(`activity.audit.${s}`)}
              </button>
            ))}
          </div>
        </div>

        <div
          className="rounded-xl overflow-hidden"
          style={{ background: 'var(--dash-card)', border: '1px solid var(--dash-border)' }}
        >
          {isLoading ? (
            <div className="p-2">
              <SkeletonList rows={10} />
            </div>
          ) : isError ? (
            // A failed load must not read as an empty log.
            <div className="p-4" role="alert">
              <EmptyState
                icon={ScrollText}
                title={t('activity.audit.loadFailedTitle')}
                description={t('activity.audit.loadFailedDescription')}
                action={{ label: t('common.refresh'), onClick: () => void refetch() }}
              />
            </div>
          ) : filtered.length === 0 ? (
            <div className="p-4">
              <EmptyState
                icon={ScrollText}
                title={t('activity.audit.emptyTitle')}
                description={t('activity.audit.emptyDescription')}
                action={{ label: t('common.refresh'), onClick: () => void refetch() }}
              />
            </div>
          ) : (
            <div className="p-2 [overflow-wrap:anywhere]">
              {filtered.map((e, i) => (
                <ActivityEntryRow key={e.id} entry={e} index={i} />
              ))}
            </div>
          )}
        </div>

        <div className="flex flex-wrap items-center justify-between gap-3">
          <p className="text-xs" style={{ color: 'var(--dash-text-dim)' }}>
            {total === 0
              ? t('activity.audit.noEntries')
              : isFiltering
                ? t(
                    'activity.audit.filteredShowing',
                    'Showing {{shown}} of {{total}} on this page',
                    {
                      shown: filtered.length,
                      total,
                    }
                  )
                : t('activity.audit.range', { start: rangeStart, end: rangeEnd, total })}
          </p>
          <div className="flex flex-wrap items-center gap-2">
            <Button
              variant="secondary"
              disabled={page <= 1 || isFetching}
              onClick={() => setPage((p) => Math.max(1, p - 1))}
            >
              <ChevronLeft size={14} className="rtl:rotate-180" />
              {t('activity.audit.previous')}
            </Button>
            <span className="text-xs" style={{ color: 'var(--dash-text-muted)' }}>
              {t('activity.audit.page', { page, pages: totalPages })}
            </span>
            <Button
              variant="secondary"
              disabled={page >= totalPages || isFetching}
              onClick={() => setPage((p) => Math.min(totalPages, p + 1))}
            >
              {t('activity.audit.next')}
              <ChevronRight size={14} className="rtl:rotate-180" />
            </Button>
          </div>
        </div>
      </div>
    </>
  );
};

export default Audit;
