import React, { useState } from 'react';
import { useParams } from '@tanstack/react-router';
import { useTranslation } from 'react-i18next';
import { ExternalLink, FileText, Rocket, Undo2 } from 'lucide-react';
import { FLAG_KEYS, useFeatureFlag } from '@voxire/config';
import { HelmetContainer } from '@voxire/components';
import { EmptyState } from '../../../../shared/components/dash/EmptyState';
import { useFlowStore } from '../../shared/stores/flowStore';
import { useTasks } from '../tasks/useTasks';
import { useOpenTask } from '../../shared/lib/useOpenTask';
import { useProjectRealtime } from '../../shared/lib/useProjectRealtime';
import { useCanEditTask } from '../../shared/lib/currentUser';
import { formatShortDate } from '../../shared/lib/utils';
import { hasQueryFailed } from '../../shared/lib/queryFailureUtils';
import { ListLoadFailed } from '../../shared/components/ListLoadFailed';
import { ProjectUnavailable } from '../../shared/components/ProjectUnavailable';
import TaskTypeIcon from '../../shared/components/TaskTypeIcon';
import { toTaskType } from '../../shared/lib/taskHierarchy';
import ProjectViewTabs from './ProjectViewTabs';
import { useCurrentProject } from './useCurrentProject';
import { useDeleteRelease, useProjectReleases, type ProjectRelease } from './useReleases';
import { useIsDeveloperProject } from '../projects-v2/useDeveloperMode';
import { PreviewRouteUnavailable } from '../../shared/components/PreviewRouteUnavailable';
import ConfirmDialog from '../../shared/components/ConfirmDialog';
import { activeTasks } from '../../shared/lib/taskArchiveUtils';
import MarkReleasedDialog from './releases/MarkReleasedDialog';
import ChangelogDialog from './releases/ChangelogDialog';

/**
 * Project Releases (T-378): what shipped to production, newest first. A
 * production deploy or a published GitHub release of the project's
 * repositories adds a release of the merged work; "Mark released" records one
 * by hand.
 */
const ProjectReleases: React.FC = () => {
  const { t } = useTranslation();
  const { projectId = '' } = useParams({ strict: false });
  const [markOpen, setMarkOpen] = useState(false);
  // The same check as the API: flow:tasks:edit and a project member.
  const canMark = useCanEditTask(projectId);
  const releasesOn = useFeatureFlag(FLAG_KEYS.APP_FLOW_RELEASES);
  // Changelogs (T-382) have their own switch; off, the button is absent.
  const changelogOn = useFeatureFlag(FLAG_KEYS.APP_FLOW_CHANGELOG);
  const isDeveloper = useIsDeveloperProject(projectId);
  useProjectRealtime(projectId);

  const { project, isLoading: projectLoading, loadFailed, refetch } = useCurrentProject(projectId);
  const releasesQuery = useProjectReleases(projectId, releasesOn && isDeveloper);
  const tasksQuery = useTasks({ projectId, compact: true });
  const releases = releasesQuery.data?.pages.flatMap((page) => page.releases) ?? [];

  // Reachable by URL on any project, so the screen itself checks.
  if (!releasesOn || (project && !isDeveloper)) {
    return <PreviewRouteUnavailable />;
  }

  if (!project) {
    return (
      <ProjectUnavailable
        projectId={projectId}
        isLoading={projectLoading}
        loadFailed={loadFailed}
        onRetry={() => void refetch()}
      />
    );
  }

  if (loadFailed || hasQueryFailed(releasesQuery)) {
    return (
      <ListLoadFailed
        onRetry={() => {
          void refetch();
          void releasesQuery.refetch();
        }}
      />
    );
  }
  return (
    <div className="flex h-full flex-col">
      <HelmetContainer title={t('flow.releases.pageTitle')} />
      <ProjectViewTabs
        guide="flow.releases"
        project={project}
        projectId={projectId}
        taskCount={activeTasks(tasksQuery.data ?? []).length}
        onNewTask={() => useFlowStore.getState().setQuickCreateOpen(true)}
        rightSlot={
          canMark ? (
            <button
              type="button"
              onClick={() => setMarkOpen(true)}
              className="flow-focus flex h-7 items-center gap-1.5 rounded-sm px-2.5 text-flow-meta font-semibold hover:bg-[var(--flow-hover)]"
              style={{ border: '1px solid var(--flow-border)', color: 'var(--flow-text)' }}
            >
              <Rocket size={12} aria-hidden="true" />
              {t('flow.releases.mark')}
            </button>
          ) : undefined
        }
      />
      <div className="flex-1 overflow-auto p-4 sm:p-6">
        {releasesQuery.isLoading ? (
          <p role="status" className="text-flow-meta" style={{ color: 'var(--flow-text-muted)' }}>
            {t('flowCommon.loading')}
          </p>
        ) : releases.length === 0 ? (
          <EmptyState
            icon={Rocket}
            title={t('flow.releases.emptyTitle')}
            description={t('flow.releases.emptyBody')}
            action={
              canMark
                ? { label: t('flow.releases.mark'), onClick: () => setMarkOpen(true) }
                : undefined
            }
          />
        ) : (
          <div className="mx-auto max-w-3xl space-y-4">
            <ol className="space-y-4">
              {releases.map((release) => (
                <li key={release.id}>
                  <ReleaseCard
                    release={release}
                    actions={
                      <>
                        {changelogOn && (
                          <ChangelogButton
                            release={release}
                            projectId={projectId}
                            canEdit={canMark}
                          />
                        )}
                        {canMark && <UndoReleaseButton release={release} projectId={projectId} />}
                      </>
                    }
                  />
                </li>
              ))}
            </ol>
            {releasesQuery.hasNextPage && (
              <button
                type="button"
                onClick={() => void releasesQuery.fetchNextPage()}
                disabled={releasesQuery.isFetchingNextPage}
                className="flow-focus w-full rounded-md py-2 text-flow-meta font-medium hover:bg-[var(--flow-hover)] disabled:opacity-50"
                style={{ border: '1px solid var(--flow-border)', color: 'var(--flow-text-muted)' }}
              >
                {releasesQuery.isFetchingNextPage
                  ? t('flowCommon.loading')
                  : t('flow.releases.showOlder')}
              </button>
            )}
          </div>
        )}
      </div>
      <MarkReleasedDialog
        open={markOpen}
        onOpenChange={setMarkOpen}
        projectId={projectId}
        tasks={tasksQuery.data ?? []}
      />
    </div>
  );
};

/** One release: version, where it came from, when, and the tasks it shipped. */
export const ReleaseCard = ({
  release,
  actions,
}: {
  release: ProjectRelease;
  /** Extra buttons for the card's header, such as the changelog. */
  actions?: React.ReactNode;
}): React.JSX.Element => {
  const { t, i18n } = useTranslation();
  const openTask = useOpenTask();
  const tasks = release.tasks ?? [];
  return (
    <article
      className="rounded-xl"
      style={{ border: '1px solid var(--flow-border)', background: 'var(--flow-card)' }}
      aria-labelledby={`release-${release.id}`}
    >
      <header
        className="flex flex-wrap items-center gap-x-3 gap-y-1 px-4 py-3"
        style={{ borderBottom: tasks.length ? '1px solid var(--flow-border)' : undefined }}
      >
        <Rocket size={14} aria-hidden="true" style={{ color: 'var(--color-success)' }} />
        <h2
          id={`release-${release.id}`}
          className="text-flow-body font-semibold"
          style={{ color: 'var(--flow-text)' }}
          dir="ltr"
        >
          {release.version}
        </h2>
        <span
          className="rounded-full px-1.5 py-0.5 text-flow-meta"
          style={{ background: 'var(--flow-hover)', color: 'var(--flow-text-muted)' }}
        >
          {t(`flow.releases.source.${release.source}`, { defaultValue: release.source })}
          {release.environment ? ` · ${release.environment}` : ''}
        </span>
        <time
          dateTime={release.releasedAt}
          className="text-flow-meta"
          style={{ color: 'var(--flow-text-dim)' }}
        >
          {release.releasedAt ? formatShortDate(release.releasedAt, i18n.language) : ''}
        </time>
        <span className="text-flow-meta" style={{ color: 'var(--flow-text-dim)' }}>
          {t('flow.releases.taskCount', { count: tasks.length })}
        </span>
        <div className="ms-auto flex items-center gap-2">
          {release.url && (
            <a
              href={release.url}
              target="_blank"
              rel="noopener noreferrer"
              className="inline-flex items-center gap-1 text-flow-meta hover:underline"
              style={{ color: 'var(--flow-text-muted)' }}
            >
              <ExternalLink size={11} aria-hidden="true" />
              {t('flow.releases.openRelease')}
            </a>
          )}
          {actions}
        </div>
      </header>
      {tasks.length > 0 && (
        <ul className="divide-y divide-[var(--flow-border)]">
          {tasks.map((task) => (
            <li
              key={task.id}
              className="flex flex-wrap items-center gap-x-2 gap-y-0.5 px-4 py-2 text-flow-meta"
            >
              <TaskTypeIcon type={toTaskType(task.taskType)} />
              <span className="font-mono" style={{ color: 'var(--flow-text-dim)' }} dir="ltr">
                {task.identifier}
              </span>
              <button
                type="button"
                onClick={() => openTask(String(task.id))}
                className="flow-focus min-w-0 flex-1 truncate text-start hover:underline"
                style={{ color: 'var(--flow-text)' }}
              >
                {task.title}
              </button>
              {(task.pullRequests ?? []).map((pr) => (
                <a
                  key={pr.ref}
                  href={pr.url}
                  target="_blank"
                  rel="noopener noreferrer"
                  className="hover:underline"
                  style={{ color: 'var(--flow-text-muted)' }}
                  dir="ltr"
                >
                  {pr.ref}
                </a>
              ))}
            </li>
          ))}
        </ul>
      )}
    </article>
  );
};

/** Undo a release, after a confirmation: its tasks can ship again. */
const UndoReleaseButton = ({
  release,
  projectId,
}: {
  release: ProjectRelease;
  projectId: string;
}): React.JSX.Element => {
  const { t } = useTranslation();
  const [confirming, setConfirming] = useState(false);
  const undo = useDeleteRelease(projectId);
  return (
    <>
      <button
        type="button"
        onClick={() => setConfirming(true)}
        className="flow-focus inline-flex items-center gap-1 rounded-sm px-1.5 py-0.5 text-flow-meta hover:bg-[var(--flow-hover)]"
        style={{ color: 'var(--flow-text-muted)' }}
      >
        <Undo2 size={11} aria-hidden="true" />
        {t('flow.releases.undo')}
      </button>
      <ConfirmDialog
        open={confirming}
        onOpenChange={setConfirming}
        guide="flow.releases.undo"
        title={t('flow.releases.undoTitle', { version: release.version })}
        description={t('flow.releases.undoBody')}
        confirmLabel={t('flow.releases.undo')}
        pending={undo.isPending}
        onConfirm={() => undo.mutate(String(release.id), { onSuccess: () => setConfirming(false) })}
      />
    </>
  );
};

/** Opens the release's changelog: generated, or as saved (T-382). */
const ChangelogButton = ({
  release,
  projectId,
  canEdit,
}: {
  release: ProjectRelease;
  projectId: string;
  canEdit: boolean;
}): React.JSX.Element | null => {
  const { t } = useTranslation();
  const [open, setOpen] = useState(false);
  if (!canEdit && !release.changelogUpdatedAt) return null;
  return (
    <>
      <button
        type="button"
        onClick={() => setOpen(true)}
        className="flow-focus inline-flex items-center gap-1 rounded-sm px-1.5 py-0.5 text-flow-meta font-medium hover:bg-[var(--flow-hover)]"
        style={{ color: 'var(--flow-text)' }}
      >
        <FileText size={11} aria-hidden="true" />
        {release.changelogUpdatedAt ? t('flow.changelog.open') : t('flow.changelog.generate')}
      </button>
      <ChangelogDialog
        open={open}
        onOpenChange={setOpen}
        projectId={projectId}
        release={release}
        canEdit={canEdit}
      />
    </>
  );
};

export default ProjectReleases;
