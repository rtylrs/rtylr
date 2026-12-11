import React, { Suspense } from 'react';
import { createRoute, Outlet, Navigate, type AnyRoute } from '@tanstack/react-router';
import { AppFlagGuard, FLAG_KEYS } from '@voxire/config';
import { ErrorBoundary } from '@voxire/ui';
const FlowLayout = React.lazy(() => import('./layouts/FlowLayout'));

import PreviewRouteUnavailable from './shared/components/PreviewRouteUnavailable';
import RouteNotFound from './shared/components/RouteNotFound';
import { settingsSearchSchema } from './shared/schemas/settings';
import { myDaySearchSchema } from './shared/schemas/time';
import { taskDrawerSearchSchema } from './shared/schemas/taskDrawer';
import { taskFilterSearchSchema } from './shared/schemas/taskFilterSearch';
import { viewSearchSchema } from './shared/schemas/viewSearch';
import { useTranslation } from 'react-i18next';
import { useUserStore } from '../../shared/stores/userStore';
import { getFlowHomePath } from './navigation';
// The preview-route fallback is eager so a disabled deep link can explain its state
// without waiting for a lazy route component to load.

const ProjectBoard = React.lazy(() => import('./features/projects/ProjectBoard'));
const ProjectList = React.lazy(() => import('./features/projects/ProjectList'));
const ProjectOverview = React.lazy(() => import('./features/projects/ProjectOverview'));
const ProjectSettings = React.lazy(() => import('./features/projects/ProjectSettings'));
const ProjectTimeline = React.lazy(() => import('./features/projects/ProjectTimeline'));
const ProjectReleases = React.lazy(() => import('./features/projects/ProjectReleases'));
const ProjectCalendar = React.lazy(() => import('./features/projects/ProjectCalendar'));
const ProjectDashboard = React.lazy(() => import('./features/projects/ProjectDashboard'));
const ProjectBacklog = React.lazy(() => import('./features/projects/ProjectBacklog'));
const Inbox = React.lazy(() => import('./features/inbox/Inbox'));
const MyDay = React.lazy(() => import('./features/time/MyDay'));
const LeaveScreen = React.lazy(() => import('./features/leave/LeaveScreen'));
const DirectoryScreen = React.lazy(() => import('./features/directory/DirectoryScreen'));
const PresenceScreen = React.lazy(() => import('./features/presence/PresenceScreen'));
const TeamView = React.lazy(() => import('./features/time/TeamView'));
const TimeReports = React.lazy(() => import('./features/time/TimeReports'));
const TaskDetail = React.lazy(() => import('./features/tasks/TaskDetail'));
const Timeline = React.lazy(() => import('./features/timeline/Timeline'));
const CalendarView = React.lazy(() => import('./features/calendar/Calendar'));
const Milestones = React.lazy(() => import('./features/milestones/Milestones'));
const Cycles = React.lazy(() => import('./features/cycles/Cycles'));
const CycleDetail = React.lazy(() => import('./features/cycles/CycleDetail'));
const Views = React.lazy(() => import('./features/views/Views'));
const Roadmap = React.lazy(() => import('./features/roadmap/Roadmap'));
const Insights = React.lazy(() => import('./features/insights/Insights'));
const Team = React.lazy(() => import('./features/team/Team'));
const Triage = React.lazy(() => import('./features/triage/Triage'));
const FocusToday = React.lazy(() => import('./features/focus-today/FocusToday'));
const Start = React.lazy(() => import('./features/Start'));
const MyIssues = React.lazy(() => import('./features/tasks/MyIssues'));
const TeamTasks = React.lazy(() => import('./features/tasks/TeamTasks'));
const Archive = React.lazy(() => import('./features/archive/Archive'));
const GitHubLinkCallback = React.lazy(() => import('./features/settings/GitHubLinkCallback'));

const RouteLoading = (): React.JSX.Element => {
  const { t } = useTranslation();
  return (
    <div
      style={{
        padding: '32px',
        color: 'var(--flow-text-muted)',
        fontFamily: 'Plus Jakarta Sans, system-ui, sans-serif',
        fontSize: 'var(--text-flow-body)',
      }}
    >
      {t('flow.shell.loading')}
    </div>
  );
};

function withLayout(element: React.ReactNode): React.ReactNode {
  return (
    <ErrorBoundary>
      <Suspense fallback={<RouteLoading />}>{element}</Suspense>
    </ErrorBoundary>
  );
}

function previewRoute(element: React.ReactNode): React.ReactNode {
  return (
    <AppFlagGuard
      flag={FLAG_KEYS.APP_FLOW_PREVIEW_ROUTES}
      fallback={withLayout(<PreviewRouteUnavailable />)}
    >
      {withLayout(element)}
    </AppFlagGuard>
  );
}

export function createFlowRoutes<TParent extends AnyRoute>(parent: TParent) {
  const rootRoute = createRoute({
    getParentRoute: () => parent,
    path: 'flow',
    validateSearch: taskDrawerSearchSchema
      .extend(taskFilterSearchSchema.shape)
      .extend(viewSearchSchema.shape),
    component: () => (
      <Suspense fallback={<RouteLoading />}>
        <FlowLayout>
          <Outlet />
        </FlowLayout>
      </Suspense>
    ),
  });

  const indexRoute = createRoute({
    getParentRoute: () => rootRoute,
    path: '/',
    component: () => {
      const user = useUserStore((state) => state.user);
      return <Navigate to={getFlowHomePath(user)} replace search={rootRoute.useSearch()} />;
    },
  });

  const startRoute = createRoute({
    getParentRoute: () => rootRoute,
    path: '/start',
    component: () => withLayout(<Start />),
  });

  const projectBoardRoute = createRoute({
    getParentRoute: () => rootRoute,
    path: '/p/$projectId',
    component: () => withLayout(<ProjectBoard />),
  });

  const projectBoardExplicitRoute = createRoute({
    getParentRoute: () => rootRoute,
    path: '/p/$projectId/board',
    component: () => withLayout(<ProjectBoard />),
  });

  const projectListRoute = createRoute({
    getParentRoute: () => rootRoute,
    path: '/p/$projectId/list',
    component: () => withLayout(<ProjectList />),
  });

  const projectOverviewRoute = createRoute({
    getParentRoute: () => rootRoute,
    path: '/p/$projectId/overview',
    component: () => previewRoute(<ProjectOverview />),
  });

  const projectTimelineRoute = createRoute({
    getParentRoute: () => rootRoute,
    path: '/p/$projectId/timeline',
    component: () => withLayout(<ProjectTimeline />),
  });

  const projectReleasesRoute = createRoute({
    getParentRoute: () => rootRoute,
    path: '/p/$projectId/releases',
    component: () => withLayout(<ProjectReleases />),
  });

  const projectCalendarRoute = createRoute({
    getParentRoute: () => rootRoute,
    path: '/p/$projectId/calendar',
    component: () => withLayout(<ProjectCalendar />),
  });

  const projectDashboardRoute = createRoute({
    getParentRoute: () => rootRoute,
    path: '/p/$projectId/dashboard',
    component: () => withLayout(<ProjectDashboard />),
  });

  const projectBacklogRoute = createRoute({
    getParentRoute: () => rootRoute,
    path: '/p/$projectId/backlog',
    component: () => withLayout(<ProjectBacklog />),
  });

  const projectSettingsRoute = createRoute({
    getParentRoute: () => rootRoute,
    path: '/p/$projectId/settings',
    component: () => withLayout(<ProjectSettings />),
  });

  const taskDetailRoute = createRoute({
    getParentRoute: () => rootRoute,
    path: '/task/$id',
    component: () => withLayout(<TaskDetail />),
  });

  const AllProjects = React.lazy(() => import('./features/projects-v2/AllProjects'));

  // "My tasks" shows every task assigned to the user across all workspaces and
  // projects (it is not workspace-scoped): a single cross-project board.
  const teamTasksRoute = createRoute({
    getParentRoute: () => rootRoute,
    path: '/team-tasks',
    component: () => withLayout(<TeamTasks />),
  });

  const myIssuesRoute = createRoute({
    getParentRoute: () => rootRoute,
    path: '/my-issues',
    component: () => withLayout(<MyIssues />),
  });

  const allProjectsRoute = createRoute({
    getParentRoute: () => rootRoute,
    path: '/projects',
    component: () => withLayout(<AllProjects />),
  });

  const todayRoute = createRoute({
    getParentRoute: () => rootRoute,
    path: '/today',
    component: () => withLayout(<FocusToday />),
  });

  const timelineRoute = createRoute({
    getParentRoute: () => rootRoute,
    path: '/timeline',
    component: () => previewRoute(<Timeline />),
  });

  const calendarRoute = createRoute({
    getParentRoute: () => rootRoute,
    path: '/calendar',
    component: () => withLayout(<CalendarView />),
  });

  const milestonesRoute = createRoute({
    getParentRoute: () => rootRoute,
    path: '/milestones',
    component: () => withLayout(<Milestones />),
  });

  const cyclesRoute = createRoute({
    getParentRoute: () => rootRoute,
    path: '/cycles',
    component: () => withLayout(<Cycles />),
  });

  const cycleDetailRoute = createRoute({
    getParentRoute: () => rootRoute,
    path: '/cycles/$cycleId',
    component: () => withLayout(<CycleDetail />),
  });

  const viewsRoute = createRoute({
    getParentRoute: () => rootRoute,
    path: '/views',
    component: () => withLayout(<Views />),
  });

  const roadmapRoute = createRoute({
    getParentRoute: () => rootRoute,
    path: '/roadmap',
    component: () => previewRoute(<Roadmap />),
  });

  const insightsRoute = createRoute({
    getParentRoute: () => rootRoute,
    path: '/insights',
    component: () => previewRoute(<Insights />),
  });

  const teamRoute = createRoute({
    getParentRoute: () => rootRoute,
    path: '/team',
    component: () => previewRoute(<Team />),
  });

  const triageRoute = createRoute({
    getParentRoute: () => rootRoute,
    path: '/triage',
    component: () => withLayout(<Triage />),
  });

  const archiveRoute = createRoute({
    getParentRoute: () => rootRoute,
    path: '/archive',
    component: () => withLayout(<Archive />),
  });

  const inboxRoute = createRoute({
    getParentRoute: () => rootRoute,
    path: '/inbox',
    component: () => withLayout(<Inbox />),
  });

  const myDayRoute = createRoute({
    getParentRoute: () => rootRoute,
    path: '/time',
    validateSearch: myDaySearchSchema,
    component: () => withLayout(<MyDay />),
  });

  const leaveRoute = createRoute({
    getParentRoute: () => rootRoute,
    path: '/leave',
    component: () => withLayout(<LeaveScreen />),
  });

  const teamViewRoute = createRoute({
    getParentRoute: () => rootRoute,
    path: '/time/team',
    component: () => withLayout(<TeamView />),
  });

  const timeReportsRoute = createRoute({
    getParentRoute: () => rootRoute,
    path: '/time/reports',
    component: () => withLayout(<TimeReports />),
  });

  const directoryRoute = createRoute({
    getParentRoute: () => rootRoute,
    path: '/directory',
    component: () => withLayout(<DirectoryScreen />),
  });

  const presenceRoute = createRoute({
    getParentRoute: () => rootRoute,
    path: '/presence',
    component: () => withLayout(<PresenceScreen />),
  });

  // The GitHub App's Callback URL for member account linking.
  const githubCallbackRoute = createRoute({
    getParentRoute: () => rootRoute,
    path: '/github/callback',
    component: () => withLayout(<GitHubLinkCallback />),
  });

  const settingsRoute = createRoute({
    getParentRoute: () => rootRoute,
    path: '/settings',
    validateSearch: settingsSearchSchema,
    component: () => <Navigate to="/settings/flow" replace search={settingsRoute.useSearch()} />,
  });

  const catchAllRoute = createRoute({
    getParentRoute: () => rootRoute,
    path: '$',
    component: RouteNotFound,
  });

  return rootRoute.addChildren([
    indexRoute,
    startRoute,

    projectBoardRoute,
    projectBoardExplicitRoute,
    projectListRoute,
    projectOverviewRoute,
    projectTimelineRoute,
    projectReleasesRoute,
    projectCalendarRoute,
    projectDashboardRoute,
    projectBacklogRoute,
    projectSettingsRoute,
    taskDetailRoute,
    myIssuesRoute,
    teamTasksRoute,
    allProjectsRoute,
    todayRoute,
    timelineRoute,
    calendarRoute,
    milestonesRoute,
    cyclesRoute,
    cycleDetailRoute,
    viewsRoute,
    roadmapRoute,
    insightsRoute,
    teamRoute,
    triageRoute,
    archiveRoute,
    inboxRoute,
    myDayRoute,
    leaveRoute,
    teamViewRoute,
    timeReportsRoute,
    directoryRoute,
    presenceRoute,
    githubCallbackRoute,
    settingsRoute,
    catchAllRoute,
  ]);
}
