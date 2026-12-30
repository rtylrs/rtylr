import path from 'node:path';
import { QueryClient, QueryClientProvider } from '@tanstack/react-query';
import { cleanup, render, screen } from '@testing-library/react';
import { beforeEach, describe, expect, it, vi } from 'vitest';
import {
  createRouter,
  createMemoryHistory,
  RouterProvider,
  useParams,
} from '@tanstack/react-router';
import { initTestI18nFrom } from '../test/i18nTestInstance';
import { createEffectiveAccess } from '../test/effectiveAccess';
import { useUserStore } from './shared/stores/userStore';
import { router as appRouter } from './router';
import { useSettingsModalStore } from './features/settings/settingsModalStore';
import { modalRouteTree } from './features/settings/SettingsModal';

const flags = vi.hoisted(() => ({ register: false }));
vi.mock('@voxire/config', async (original) => {
  const config = await original<typeof import('@voxire/config')>();
  return {
    ...config,
    AppFlagGuard: (props: React.ComponentProps<typeof config.AppFlagGuard>) =>
      flags.register && props.flag === config.FLAG_KEYS.APP_POS_REGISTER ? (
        <>{props.children}</>
      ) : (
        <config.AppFlagGuard {...props} />
      ),
  };
});
vi.mock('./shared/utils/BusinessRoute', async () => {
  const { Outlet } = await import('@tanstack/react-router');
  return { BusinessRoute: () => <Outlet /> };
});
vi.mock('./modules/flow/layouts/FlowLayout', () => ({
  default: ({ children }: { children: React.ReactNode }) => (
    <section aria-label="Flow app">{children}</section>
  ),
}));
vi.mock('./modules/flow/features/settings/FlowSettings', () => ({
  default: () => <h1>Notification preferences</h1>,
}));
vi.mock('./modules/insights/features/settings/Settings', () => ({
  default: () => <h1>Report preferences</h1>,
}));
vi.mock('./modules/flow/features/tasks/MyIssues', () => ({ default: () => <h1>My tasks</h1> }));
vi.mock('./modules/flow/features/projects/ProjectBoard', () => ({
  default: function ProjectBoard() {
    return <h1>Project {useParams({ strict: false }).projectId}</h1>;
  },
}));
vi.mock('./modules/flow/features/Start', () => ({ default: () => <h1>Create in Flow</h1> }));
vi.mock('./features/activity/till/TillHistory', () => ({
  default: () => <h1>Till lines</h1>,
}));
vi.mock('./features/menu/Menu.tsx', () => ({ default: () => <h1>Admin menu</h1> }));
vi.mock('./modules/public-menu/screens/Public/SlugLanding/SlugLanding', () => ({
  default: () => <h1>Slug landing</h1>,
}));
const locales = path.resolve(import.meta.dirname, 'locales');
const publicMenuLocales = path.resolve(import.meta.dirname, 'modules/public-menu/locales');
beforeEach(async () => {
  flags.register = false;
  await initTestI18nFrom(locales, 'en', [publicMenuLocales]);
  useSettingsModalStore.setState({ path: null });
  useUserStore.setState({
    user: { effectiveAccess: createEffectiveAccess('flow', { isOwner: true }) },
  });
});
async function open(url: string) {
  const queryClient = new QueryClient({
    defaultOptions: { queries: { retry: false } },
  });
  const router = createRouter({
    routeTree: appRouter.options.routeTree,
    defaultNotFoundComponent: appRouter.options.defaultNotFoundComponent,
    history: createMemoryHistory({ initialEntries: [url] }),
  });
  await router.load();
  render(
    <QueryClientProvider client={queryClient}>
      <RouterProvider router={router} />
    </QueryClientProvider>
  );
  return router;
}
describe('Portal native app routes', () => {
  it('opens settings in the modal instead of navigating to a settings page', async () => {
    const router = await open('/settings/flow');
    expect(useSettingsModalStore.getState().path).toBe('/settings/flow');
    // A direct visit has no page behind it, so it lands on home.
    expect(router.state.location.pathname).toBe('/');
    expect(screen.queryByRole('heading', { name: 'Notification preferences' })).toBeNull();
  });
  it.each(['/security', '/api-keys'])('opens %s in the settings modal', async (url) => {
    await open(url);
    expect(useSettingsModalStore.getState().path).toBe(url);
  });
  it('opens the till History only while the business has the POS flag', async () => {
    await open('/audit/till');
    expect(await screen.findByRole('heading', { name: 'Coming soon' })).toBeVisible();
    expect(screen.queryByRole('heading', { name: 'Till lines' })).toBeNull();
    cleanup();

    flags.register = true;
    // A location manager without any Dash permission.
    useUserStore.setState({
      user: {
        effectiveAccess: createEffectiveAccess('pos', { permissions: ['pos:history:view'] }),
      },
    });
    const router = await open('/audit/till');
    expect(await screen.findByRole('heading', { name: 'Till lines' })).toBeVisible();
    expect(router.state.location.pathname).toBe('/audit/till');
  });
  it('keeps Flow project deep links under their native prefix', async () => {
    await open('/flow/p/42');
    expect(await screen.findByRole('heading', { name: 'Project 42' })).toBeVisible();
    expect(screen.getByRole('region', { name: 'Flow app' })).toBeVisible();
  });
  it.each([
    ['/flow/p/10?openTask=%22448%22', '448'],
    ['/flow/p/10?openTask=980', '980'],
    ['/flow/p/10?openTask=%22448', '448'],
  ])('loads direct Flow task deep link %s with normalized openTask %s', async (url, expected) => {
    const router = await open(url);
    expect(await screen.findByRole('heading', { name: 'Project 10' })).toBeVisible();
    expect((router.state.location.search as { openTask?: string }).openTask).toBe(expected);
  });
  it.each(['/settings/notifications', '/notifications/settings'])(
    'opens notification settings from direct link %s',
    async (url) => {
      await open(url);
      await vi.waitFor(() =>
        expect(useSettingsModalStore.getState().path).toBe('/settings/notifications')
      );
    }
  );
  it.each(['/unknown-portal-page', '/unknown/deep/path'])(
    'renders the Portal NoMatch page instead of bare router text for %s',
    async (url) => {
      await open(url);
      expect(await screen.findByRole('heading', { name: 'Page not found' })).toBeVisible();
      expect(screen.getByRole('button', { name: 'Go home' })).toBeVisible();
    }
  );
  it('lands read-only members in their task list', async () => {
    useUserStore.setState({
      user: {
        effectiveAccess: createEffectiveAccess('flow', { permissions: ['flow:tasks:view'] }),
      },
    });
    const router = await open('/flow');
    expect(await screen.findByRole('heading', { name: 'My tasks' })).toBeVisible();
    expect(router.state.location.pathname).toBe('/flow/my-issues');
  });
  it('lands write-only members in their permitted actions', async () => {
    useUserStore.setState({
      user: {
        effectiveAccess: createEffectiveAccess('flow', { permissions: ['flow:tasks:create'] }),
      },
    });
    const router = await open('/flow');
    expect(await screen.findByRole('heading', { name: 'Create in Flow' })).toBeVisible();
    expect(router.state.location.pathname).toBe('/flow/start');
  });
  it.each(['/flow/settings', '/insights/settings'])(
    'sends the old settings bookmark %s to shared settings',
    async (url) => {
      await open(url + '?section=time');
      expect(useSettingsModalStore.getState().path).toBe(
        url.startsWith('/flow') ? '/settings/flow?section=time' : '/settings/insights'
      );
    }
  );
  // Settings sections look routes up by id (FlowSettings uses
  // getRouteApi('/business/settings/flow')), so both routers must agree on them.
  it('gives every settings route the same id in the settings modal router', () => {
    const modalRouter = createRouter({ routeTree: modalRouteTree, context: { leave: vi.fn() } });
    const settingsIds = Object.keys(appRouter.routesById).filter((id) =>
      /^\/business\/(settings|security|api-keys)(\/|$)/.test(id)
    );
    expect(settingsIds.length).toBeGreaterThan(10);
    expect(settingsIds.filter((id) => !(id in modalRouter.routesById))).toEqual([]);
  });
  it('sends the old webhooks page to Automations', async () => {
    const router = await open('/webhooks');
    await vi.waitFor(() => expect(router.state.location.pathname).toBe('/automations/webhooks'));
    expect(useSettingsModalStore.getState().path).toBeNull();
  });
});

describe('Public menu routes', () => {
  it('serves the slug landing to an unauthenticated visitor without redirecting', async () => {
    const router = await open('/some-business/menu');
    expect(await screen.findByRole('heading', { name: 'Slug landing' })).toBeVisible();
    // No bounce to the auth app: the location is left as visited.
    expect(router.state.location.pathname).toBe('/some-business/menu');
  });

  it('redirects the authenticated admin /menu route to /menus/items', async () => {
    const router = await open('/menu');
    expect(await screen.findByRole('heading', { name: 'Admin menu' })).toBeVisible();
    await vi.waitFor(() => expect(router.state.location.pathname).toBe('/menus/items'));
  });
});
