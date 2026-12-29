import { GuideBeside } from '../../../../../shared/components/GuideBeside';
import React, { useState } from 'react';
import { useTranslation } from 'react-i18next';
import {
  Code2,
  CheckCircle2,
  Circle,
  Copy,
  ExternalLink,
  Loader2,
  MinusCircle,
  QrCode,
  XCircle,
} from 'lucide-react';
import { QRCode } from 'react-qrcode-logo';
import { toast } from 'sonner';
import { useTaskLinks } from '../useTaskLinks';
import { useTaskPullRequests, type TaskPullRequest } from '../useTaskPullRequests';
import ChecksDot from '../../../shared/components/ChecksDot';
import ReleasedBadge from '../../../shared/components/ReleasedBadge';
import { FLAG_KEYS, useFeatureFlag } from '@voxire/config';
import { formatRelativeTime } from '../../../../../shared/lib/dateUtils';

// Link kinds that describe code, builds or runtime errors for this task.
const CODE_LINK_KINDS = new Set([
  'github_pr',
  'github_issue',
  'gitlab_mr',
  'gitlab_issue',
  'vercel',
  'netlify',
  'sentry',
]);

/**
 * Development section of the task panel, shown only on developer projects.
 * Lists the task's code links; the dev fields are filled in by the
 * dev-planning work that follows.
 */
const DevelopmentSection = ({
  taskId,
  typeLabel,
  branchName,
  points,
  released,
}: {
  taskId: string;
  /** The task's type, translated. */
  typeLabel?: string;
  /** A suggested git branch for the task, prefixed by its type (T-380). */
  branchName?: string;
  /** The task's story points as the project's scale shows them. */
  points?: string;
  /** The release that shipped the task (T-378), when one has. */
  released?: { version?: string; at?: string; asVersion?: boolean };
}): React.JSX.Element => {
  const { t } = useTranslation();
  const { data: links = [] } = useTaskLinks(taskId);
  const codeLinks = links.filter((link) => CODE_LINK_KINDS.has(link.kind ?? ''));
  const hasPullRequests = codeLinks.some((link) => link.kind === 'github_pr');
  const { data: pullRequests = [] } = useTaskPullRequests(taskId, hasPullRequests);
  const pullRequestByRef = new Map(pullRequests.map((pr) => [pr.ref ?? '', pr]));
  const previewsOn = useFeatureFlag(FLAG_KEYS.APP_FLOW_PREVIEWS);
  const latestPreview = previewsOn ? newestReadyPreview(pullRequests) : undefined;
  const fields = [
    { key: 'type', label: t('flow.taskDetail.devType'), value: typeLabel },
    { key: 'points', label: t('flow.taskDetail.devPoints'), value: points },
    { key: 'branch', label: t('flow.taskDetail.devBranch'), value: branchName },
  ];
  return (
    <section className="mb-8" aria-labelledby="flow-task-development-heading">
      <div className="flex items-center gap-2 mb-3">
        <Code2 size={12} aria-hidden style={{ color: 'var(--flow-text-muted)' }} />
        <GuideBeside guide="flow.task.development" className="min-h-11 gap-4 pe-3.5">
          <h3
            id="flow-task-development-heading"
            className="text-flow-meta font-semibold uppercase tracking-wider"
            style={{ color: 'var(--flow-text-muted)' }}
          >
            {t('flow.taskDetail.development')}
          </h3>
        </GuideBeside>
        <span
          className="text-flow-meta px-1.5 rounded-sm"
          style={{ background: 'var(--flow-hover)', color: 'var(--flow-text-dim)' }}
        >
          {t('flowCommon.comingSoon')}
        </span>
        <ReleasedBadge
          version={released?.version}
          releasedAt={released?.at}
          asVersion={released?.asVersion}
        />
      </div>
      {latestPreview && (
        <a
          href={latestPreview.url}
          target="_blank"
          rel="noopener noreferrer"
          className="flow-focus mb-3 flex w-full items-center justify-center gap-2 rounded-lg px-4 py-2.5 text-flow-body font-semibold"
          style={{ background: 'var(--flow-action-bg)', color: 'var(--flow-on-accent)' }}
        >
          <ExternalLink size={14} aria-hidden="true" />
          {t('flow.previews.open')}
          {latestPreview.environment?.toLowerCase() !== 'preview' && (
            <span className="font-normal opacity-80">{latestPreview.environment}</span>
          )}
        </a>
      )}
      <dl className="grid grid-cols-3 gap-2 mb-3">
        {fields.map((field) => (
          <div
            key={field.key}
            className="rounded-md px-3 py-2"
            style={{
              background: 'var(--flow-input-bg)',
              border: '1px solid var(--flow-border-control)',
            }}
          >
            <dt className="text-flow-meta" style={{ color: 'var(--flow-text-muted)' }}>
              {field.label}
            </dt>
            <dd
              className="flex min-w-0 items-center gap-1 text-flow-meta"
              style={{ color: field.value ? 'var(--flow-text)' : 'var(--flow-text-dim)' }}
            >
              <span className={field.key === 'branch' ? 'truncate font-mono' : undefined} dir="ltr">
                {field.value ?? t('flow.taskDetail.devNotSet')}
              </span>
              {field.key === 'branch' && field.value && (
                <button
                  type="button"
                  aria-label={t('flow.taskDetail.copyBranch')}
                  title={t('flow.taskDetail.copyBranch')}
                  onClick={async () => {
                    try {
                      await navigator.clipboard.writeText(field.value ?? '');
                      toast.success(t('flow.taskDetail.branchCopied'));
                    } catch {
                      toast.error(t('flowErrors.generic'));
                    }
                  }}
                  className="flow-focus shrink-0 rounded-sm p-0.5 hover:bg-[var(--flow-hover)]"
                  style={{ color: 'var(--flow-text-muted)' }}
                >
                  <Copy size={11} aria-hidden="true" />
                </button>
              )}
            </dd>
          </div>
        ))}
      </dl>
      {codeLinks.length > 0 ? (
        <ul className="space-y-1">
          {codeLinks.map((link) => (
            <li key={link.id} className="flex flex-wrap items-baseline gap-x-2 text-flow-meta">
              <a
                href={link.url}
                target="_blank"
                rel="noopener noreferrer"
                className="min-w-0 truncate font-medium hover:underline"
                style={{ color: 'var(--flow-text)' }}
              >
                {link.title || pullRequestByRef.get(link.ref ?? '')?.title || link.ref || link.url}
              </a>
              {link.title && link.ref && (
                <span className="shrink-0" style={{ color: 'var(--flow-text-dim)' }}>
                  {link.ref}
                </span>
              )}
              {link.state && (
                <span className="shrink-0" style={{ color: 'var(--flow-text-dim)' }}>
                  {t(`flow.taskDetail.linkState.${link.state}`, { defaultValue: link.state })}
                </span>
              )}
              {link.kind === 'github_pr' && (
                <>
                  <PullRequestChecks pr={pullRequestByRef.get(link.ref ?? '')} />
                  {previewsOn && <PullRequestPreviews pr={pullRequestByRef.get(link.ref ?? '')} />}
                </>
              )}
            </li>
          ))}
        </ul>
      ) : (
        <p className="text-flow-meta" style={{ color: 'var(--flow-text-dim)' }}>
          {t('flow.taskDetail.developmentEmpty')}
        </p>
      )}
    </section>
  );
};

type CheckLook = { icon: typeof Circle; color: string; key: string };

function checkLook(status?: string, conclusion?: string): CheckLook {
  if (status !== 'completed') {
    return { icon: Loader2, color: 'var(--flow-warn-fg)', key: 'running' };
  }
  switch (conclusion) {
    case 'success':
      return { icon: CheckCircle2, color: 'var(--color-success)', key: 'passed' };
    case 'neutral':
    case 'skipped':
    case 'stale':
      return { icon: MinusCircle, color: 'var(--flow-text-dim)', key: 'skipped' };
    default:
      return { icon: XCircle, color: 'var(--flow-danger-fg)', key: 'failed' };
  }
}

/**
 * The CI checks on a linked pull request's head commit (T-376): overall state,
 * then each check with a link to its log.
 */
const PullRequestChecks = ({ pr }: { pr?: TaskPullRequest }): React.JSX.Element | null => {
  const { t } = useTranslation();
  if (!pr) return null;
  if (!pr.known) {
    return (
      <p className="w-full ps-4 text-flow-meta" style={{ color: 'var(--flow-text-dim)' }}>
        {t('flow.checks.waiting')}
      </p>
    );
  }
  const checks = pr.checks ?? [];
  return (
    <div className="w-full ps-4">
      <p
        className="flex items-center gap-1.5 text-flow-meta"
        style={{ color: 'var(--flow-text-muted)' }}
      >
        <ChecksDot state={pr.checksState} />
        {t(`flow.checks.summary.${pr.checksState || 'none'}`, { count: checks.length })}
      </p>
      {checks.length > 0 && (
        <ul className="mt-0.5 space-y-0.5">
          {checks.map((check) => {
            const look = checkLook(check.status, check.conclusion);
            const Icon = look.icon;
            return (
              <li key={check.name} className="flex items-center gap-1.5 text-flow-meta">
                <Icon size={11} aria-hidden="true" style={{ color: look.color }} />
                <span className="sr-only">{t(`flow.checks.check.${look.key}`)}</span>
                {check.detailsUrl ? (
                  <a
                    href={check.detailsUrl}
                    target="_blank"
                    rel="noopener noreferrer"
                    className="truncate hover:underline"
                    style={{ color: 'var(--flow-text)' }}
                    title={t('flow.checks.openLog')}
                  >
                    {check.name}
                  </a>
                ) : (
                  <span className="truncate" style={{ color: 'var(--flow-text)' }}>
                    {check.name}
                  </span>
                )}
              </li>
            );
          })}
        </ul>
      )}
    </div>
  );
};

type Preview = NonNullable<TaskPullRequest['previews']>[number];

/**
 * The newest preview ready to open across the task's open and draft PRs
 * (T-377). A merged or closed PR's previews are usually torn down.
 */
export function newestReadyPreview(pullRequests: TaskPullRequest[]): Preview | undefined {
  return pullRequests
    .filter((pr) => pr.state === 'open' || pr.state === 'draft')
    .flatMap((pr) => pr.previews ?? [])
    .filter((p) => p.state === 'ready' && p.url)
    .sort((a, b) => (b.updatedAt ?? '').localeCompare(a.updatedAt ?? ''))[0];
}

const PREVIEW_LOOK: Record<string, { icon: typeof Circle; color: string }> = {
  building: { icon: Loader2, color: 'var(--flow-warn-fg)' },
  ready: { icon: CheckCircle2, color: 'var(--color-success)' },
  failed: { icon: XCircle, color: 'var(--flow-danger-fg)' },
  inactive: { icon: MinusCircle, color: 'var(--flow-text-dim)' },
};

function isExpoBuild(url?: string): boolean {
  try {
    return !!url && new URL(url).hostname === 'expo.dev';
  } catch {
    return false;
  }
}

/**
 * A linked pull request's preview environments (T-377): GitHub deployments
 * and links posted by hosting bots, newest first. An Expo build also offers a
 * QR code to open it on a phone.
 */
const PullRequestPreviews = ({ pr }: { pr?: TaskPullRequest }): React.JSX.Element | null => {
  const { t, i18n } = useTranslation();
  const [qrFor, setQrFor] = useState<string | null>(null);
  const previews = pr?.known ? (pr.previews ?? []) : [];
  if (previews.length === 0) return null;
  return (
    <ul className="mt-1 w-full space-y-0.5 ps-4" aria-label={t('flow.previews.heading')}>
      {previews.map((preview) => {
        const look = PREVIEW_LOOK[preview.state ?? ''] ?? PREVIEW_LOOK.building;
        const Icon = look.icon;
        const key = preview.environment ?? '';
        const expo = isExpoBuild(preview.url);
        return (
          <li key={key} className="text-flow-meta">
            <div className="flex flex-wrap items-center gap-x-1.5">
              <Icon size={11} aria-hidden="true" style={{ color: look.color }} />
              <span className="font-medium" style={{ color: 'var(--flow-text)' }}>
                {preview.environment}
              </span>
              <span style={{ color: 'var(--flow-text-dim)' }}>
                {t(`flow.previews.state.${preview.state}`, { defaultValue: preview.state })}
              </span>
              {preview.url && (
                <a
                  href={preview.url}
                  target="_blank"
                  rel="noopener noreferrer"
                  className="hover:underline"
                  style={{ color: 'var(--flow-text)' }}
                >
                  {expo ? t('flow.previews.openBuild') : t('flow.previews.openLink')}
                </a>
              )}
              {preview.logUrl && (
                <a
                  href={preview.logUrl}
                  target="_blank"
                  rel="noopener noreferrer"
                  className="hover:underline"
                  style={{ color: 'var(--flow-text-muted)' }}
                >
                  {t('flow.previews.log')}
                </a>
              )}
              {expo && preview.url && (
                <button
                  type="button"
                  onClick={() => setQrFor((v) => (v === key ? null : key))}
                  aria-expanded={qrFor === key}
                  className="flow-focus inline-flex items-center gap-0.5 rounded-sm hover:underline"
                  style={{ color: 'var(--flow-text-muted)' }}
                >
                  <QrCode size={11} aria-hidden="true" />
                  {qrFor === key ? t('flow.previews.hideQr') : t('flow.previews.showQr')}
                </button>
              )}
              {preview.updatedAt && (
                <span style={{ color: 'var(--flow-text-dim)' }}>
                  {formatRelativeTime(preview.updatedAt, i18n.language)}
                </span>
              )}
            </div>
            {expo && preview.url && qrFor === key && (
              <figure className="mt-1 inline-block rounded-md bg-white p-1">
                <QRCode value={preview.url} size={112} quietZone={4} />
                <figcaption className="sr-only">{t('flow.previews.qrHint')}</figcaption>
              </figure>
            )}
          </li>
        );
      })}
    </ul>
  );
};

export default DevelopmentSection;
