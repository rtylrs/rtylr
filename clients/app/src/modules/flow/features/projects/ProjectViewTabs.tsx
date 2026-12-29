import type { GuideTopicId } from '@voxire/guide';
import { GuideBeside } from '../../../../shared/components/GuideBeside';
import React, { useEffect, useRef } from 'react';
import { Link, useLocation } from '@tanstack/react-router';
import {
  Activity,
  ListOrdered,
  LayoutGrid,
  List,
  GanttChart,
  Calendar,
  BarChart3,
  Settings as SettingsIcon,
  Plus,
  Rocket,
} from 'lucide-react';
import { useTranslation } from 'react-i18next';
import { useFeatureFlag, FLAG_KEYS } from '@voxire/config';
import { useMediaQuery } from '@voxire/utils';
import ProjectIcon from '../../shared/components/ProjectIcon';
import ProjectNotifyMenu from './components/ProjectNotifyMenu';
import { useCanAdministerProject, useCanCreateTask } from '../../shared/lib/currentUser';
import { useIsDeveloperProject } from '../projects-v2/useDeveloperMode';
import { useProject } from '../projects-v2/useAllProjects';
import RecycleBinNotice from './components/RecycleBinNotice';

interface ProjectViewTabsProps {
  guide?: GuideTopicId;
  project: { name: string; color: string; icon?: string; taskCount?: number };
  projectId: string;
  taskCount: number;
  onNewTask: () => void;
  rightSlot?: React.ReactNode;
}

type ProjectViewPath =
  | '/flow/p/$projectId'
  | '/flow/p/$projectId/overview'
  | '/flow/p/$projectId/backlog'
  | '/flow/p/$projectId/list'
  | '/flow/p/$projectId/timeline'
  | '/flow/p/$projectId/calendar'
  | '/flow/p/$projectId/releases'
  | '/flow/p/$projectId/dashboard';

interface ViewDef {
  key: string;
  /**
   * A translation key, not a label. This array is module scope, so it is built
   * before any hook can run and cannot call `t` itself; the tab resolves the
   * key at render.
   */
  labelKey: string;
  icon: React.ComponentType<{ size?: number }>;
  // A literal from the route tree, not a builder: `<Link to>` is typed against
  // the tree, so an interpolated path needs a cast, and the cast is what let
  // every one of these links keep pointing at /w/... after the routes moved.
  to: ProjectViewPath;
  match: (path: string) => boolean;
  // Route is wrapped in AppFlagGuard(APP_FLOW_PREVIEW_ROUTES) in router.tsx -
  // keep this in sync with which routes are gated there.
  previewOnly?: boolean;
  /** Shown on developer projects only. */
  developerOnly?: boolean;
}

const VIEWS: ViewDef[] = [
  {
    key: 'overview',
    labelKey: 'flow.projectViewTabs.overview',
    icon: Activity,
    to: '/flow/p/$projectId/overview',
    match: (p) => p.endsWith('/overview'),
    previewOnly: true,
  },
  {
    // Plan cycles here, work them on the board: the backlog sits before it.
    key: 'backlog',
    labelKey: 'flow.projectViewTabs.backlog',
    icon: ListOrdered,
    to: '/flow/p/$projectId/backlog',
    match: (p) => p.endsWith('/backlog'),
  },
  {
    key: 'board',
    labelKey: 'flow.projectViewTabs.board',
    icon: LayoutGrid,
    to: '/flow/p/$projectId',
    // The default project route is board - matches anything that isn't
    // explicitly another view.
    match: (p) => /^\/flow\/p\/[^/]+$/.test(p) || p.endsWith('/board'),
  },
  {
    key: 'list',
    labelKey: 'flow.projectViewTabs.list',
    icon: List,
    to: '/flow/p/$projectId/list',
    match: (p) => p.endsWith('/list'),
  },
  {
    key: 'timeline',
    labelKey: 'flow.shell.timeline',
    icon: GanttChart,
    to: '/flow/p/$projectId/timeline',
    match: (p) => p.endsWith('/timeline'),
  },
  {
    key: 'calendar',
    labelKey: 'flow.shell.calendar',
    icon: Calendar,
    to: '/flow/p/$projectId/calendar',
    match: (p) => p.endsWith('/calendar'),
  },
  {
    key: 'releases',
    labelKey: 'flow.releases.tab',
    icon: Rocket,
    to: '/flow/p/$projectId/releases',
    match: (p) => p.endsWith('/releases'),
    developerOnly: true,
  },
  {
    key: 'dashboard',
    labelKey: 'flowNav.dashboard',
    icon: BarChart3,
    to: '/flow/p/$projectId/dashboard',
    match: (p) => p.endsWith('/dashboard'),
  },
];

const scrollIntoStrip = (link: HTMLAnchorElement | null): void =>
  link?.scrollIntoView?.({ block: 'nearest', inline: 'nearest' });

/** Tailwind's `sm`: below it the header is a phone's stack of rows. */
const WIDE = '(min-width: 640px)';

const ProjectViewTabs: React.FC<ProjectViewTabsProps> = ({
  project,
  projectId,
  taskCount,
  onNewTask,
  rightSlot,
  guide,
}) => {
  const { t } = useTranslation();
  const { pathname } = useLocation();
  const canCreate = useCanCreateTask(projectId);
  const canAdminister = useCanAdministerProject(projectId);
  const showPreviewRoutes = useFeatureFlag(FLAG_KEYS.APP_FLOW_PREVIEW_ROUTES);
  const isDeveloper = useIsDeveloperProject(projectId);
  const releasesOn = useFeatureFlag(FLAG_KEYS.APP_FLOW_RELEASES);
  const { data: details } = useProject(projectId);
  // The project total excludes subtasks, archived and cancelled work. A view's rows can differ.
  const total = project.taskCount ?? details?.taskCount ?? taskCount;
  const totalLabel = t('flow.allProjects.taskCount', { count: total });
  const inRecycleBin = Boolean(details?.archivedAt);
  const visibleViews = VIEWS.filter(
    (v) =>
      (!v.previewOnly || showPreviewRoutes) &&
      (!v.developerOnly || isDeveloper) &&
      (v.key !== 'releases' || releasesOn)
  );

  const isWide = useMediaQuery(WIDE);
  const currentView = useRef<HTMLAnchorElement>(null);

  // Below `md` the views scroll sideways, and the open one may be past the edge.
  useEffect(() => {
    scrollIntoStrip(currentView.current);
  }, [pathname]);

  const tools = rightSlot && (
    <div key="tools" className="flex basis-full flex-wrap items-center gap-2 sm:contents">
      {rightSlot}
    </div>
  );

  // The padding leaves room for a focus ring, which a scrolling box would cut.
  const viewSwitcher = (
    <div
      key="views"
      className="-m-1 min-w-0 basis-[calc(100%+0.5rem)] scroll-px-8 overflow-x-auto p-1 sm:max-w-full sm:basis-auto md:m-0 md:min-w-auto md:max-w-none md:overflow-visible md:p-0"
    >
      <div
        className="flex w-max items-center rounded-md p-0.5 md:w-auto"
        style={{
          background: 'var(--flow-surface)',
          border: '1px solid var(--flow-border)',
        }}
      >
        {visibleViews.map((v) => {
          const active = v.match(pathname);
          const Icon = v.icon;
          return (
            <Link
              key={v.key}
              ref={active ? currentView : undefined}
              to={v.to}
              params={{ projectId }}
              aria-current={active ? 'page' : undefined}
              // Keyboard only: scrolling under a finger would lose the tap.
              onFocus={({ currentTarget }) => {
                if (currentTarget.matches(':focus-visible')) scrollIntoStrip(currentTarget);
              }}
              className={[
                'flex min-h-[44px] shrink-0 items-center gap-1.5 px-3 py-1 rounded-sm text-flow-meta font-medium transition-colors md:min-h-0 md:shrink md:px-2',
                active ? '' : 'hover:bg-[var(--flow-hover)]',
              ].join(' ')}
              style={
                active
                  ? { background: 'var(--accent-muted)', color: 'var(--accent-on-muted)' }
                  : { color: 'var(--flow-text-muted)' }
              }
            >
              <Icon size={11} />
              <span>{t(v.labelKey)}</span>
            </Link>
          );
        })}
      </div>
    </div>
  );

  const bell = <ProjectNotifyMenu key="bell" projectId={projectId} />;

  // Settings opens live projects only.
  const settings = canAdminister && !inRecycleBin && (
    <Link
      key="settings"
      to="/flow/p/$projectId/settings"
      params={{ projectId }}
      className="h-[44px] w-[44px] shrink-0 rounded-sm flex items-center justify-center hover:bg-[var(--flow-hover)] transition-colors md:h-7 md:w-7"
      style={{ color: 'var(--flow-text-dim)' }}
      aria-label={t('flowNav.settings')}
    >
      <SettingsIcon size={13} />
    </Link>
  );

  return (
    <>
      <div
        className="portal-flow-project-header flex flex-wrap items-center gap-2 px-4 py-2.5 shrink-0 sm:px-5 sm:py-3 md:flex-nowrap md:justify-between"
        style={{ borderBottom: '1px solid var(--flow-border)' }}
      >
        <div className="flex min-w-0 flex-1 items-center gap-2.5 sm:flex-initial sm:basis-full md:basis-auto">
          <ProjectIcon
            icon={project.icon}
            size={20}
            className="shrink-0"
            style={{ color: project.color }}
          />
          <GuideBeside guide={guide} className="gap-4 pe-3.5">
            <h1
              dir="auto"
              className="portal-flow-project-title line-clamp-2 min-w-0 font-semibold wrap-anywhere sm:block sm:truncate"
              style={{ color: 'var(--flow-text)' }}
            >
              {project.name}
            </h1>
          </GuideBeside>
          <span
            className="text-flow-meta px-1.5 py-0.5 rounded-full font-semibold shrink-0"
            style={{ background: 'var(--flow-hover)', color: 'var(--flow-text-dim)' }}
            title={totalLabel}
          >
            <span aria-hidden="true">{total}</span>
            <span className="sr-only">{totalLabel}</span>
          </span>
        </div>

        <div className="contents sm:flex sm:min-w-0 sm:basis-full sm:flex-wrap sm:items-center sm:gap-2 md:min-w-auto md:basis-auto">
          {/* Rendered in the order each width shows it, so focus follows the eye. */}
          {isWide ? [tools, viewSwitcher, bell, settings] : [bell, settings, viewSwitcher, tools]}

          {/* Below `sm` the plus in the top bar opens the same form. */}
          {canCreate && (
            <button
              type="button"
              onClick={onNewTask}
              className="hidden items-center gap-1.5 h-7 px-2.5 rounded-sm text-flow-meta font-semibold transition-opacity hover:opacity-90 sm:flex"
              style={{ background: 'var(--flow-action-bg)', color: 'var(--flow-on-accent)' }}
            >
              <Plus size={12} strokeWidth={2.5} /> {t('flow.shell.newTask')}
            </button>
          )}
        </div>
      </div>
      {inRecycleBin && (
        <RecycleBinNotice
          projectId={projectId}
          purgeAt={details?.purgeAt}
          canRestore={canAdminister}
        />
      )}
    </>
  );
};

export default ProjectViewTabs;
