import { createRecruitRoutes } from './modules/recruit/routes';
import { createPublicMenuRoutes, createTenantMenuRoutes } from './modules/public-menu/routes';
import React, { Suspense } from 'react';
import { z } from 'zod';
import {
  createRootRoute,
  createRoute,
  createRouter,
  Outlet,
  Navigate,
  redirect,
} from '@tanstack/react-router';
import { ErrorBoundary } from '@voxire/ui';
import { Spinner } from '@voxire/components';
import { FullScreenLoader } from './shared/components/FullScreenLoader';
import { BusinessRoute } from './shared/utils/BusinessRoute';
import NoMatch from './features/extras/NoMatch';
import { createFlowRoutes } from './modules/flow/routes';
import { tillHistorySearchSchema } from './features/activity/till/search';
import { AppFlagGuard, FLAG_KEYS, isTenantMenuHost, resolveAppUrl } from '@voxire/config';
import { createCrmRoutes } from './modules/crm/routes';
import { createHrRoutes } from './modules/hr/routes';
import { createFinanceRoutes } from './modules/finance/routes';
import { createErpRoutes } from './modules/erp/routes';
import { createInsightsRoutes } from './modules/insights/routes';
import { notificationsSearchSchema } from './features/notifications/views';
import { createSettingsRoutes } from './features/settings/settingsRoutes';
import { openInSettingsModal } from './features/settings/settingsModalStore';
import { useUserStore } from './shared/stores/userStore';
import { canManageDash } from './shared/utils/canManageDash';
import { requireDashManagement } from './shared/utils/requireDashManagement';

const Orders = React.lazy(() => import('./features/orders/Orders'));
const Home = React.lazy(() => import('./features/home/Home'));
const Menu = React.lazy(() => import('./features/menu/Menu.tsx'));
const CreateItem = React.lazy(() => import('./features/menu/Components/CreateItem.tsx'));
const CreateBanner = React.lazy(() => import('./features/menu/Components/CreateBanner.tsx'));
const QrCodes = React.lazy(() => import('./features/qr-codes/QrCodes.tsx'));
const QrCode = React.lazy(() => import('./features/qr-codes/QrCode.tsx'));
const Design = React.lazy(() => import('./features/design/Design.tsx'));
const MenuOverviewPage = React.lazy(() => import('./features/menu-app/MenuOverviewPage.tsx'));
const MenuPagesPage = React.lazy(() => import('./features/menu-app/MenuPagesPage.tsx'));
const MenuReviewsPage = React.lazy(() => import('./features/menu-app/MenuReviewsPage.tsx'));
const MenuPromosPage = React.lazy(() => import('./features/menu-app/MenuPromosPage.tsx'));
const MenuAnalyticsPage = React.lazy(() => import('./features/menu-app/MenuAnalyticsPage.tsx'));
const MenuSettingsPage = React.lazy(() => import('./features/menu-app/MenuSettingsPage.tsx'));
const Automations = React.lazy(() => import('./features/automations/Automations'));
const Webhooks = React.lazy(() => import('./features/developer/Webhooks'));
const AutomationBuilder = React.lazy(() => import('./features/automations/AutomationBuilder'));
const CaretWorkspace = React.lazy(() => import('./features/caret/CaretWorkspace'));

const Extensions = React.lazy(() => import('./features/extensions/Extensions'));

const Team = React.lazy(() => import('./features/team/Team'));
const InviteUser = React.lazy(() => import('./features/team/InviteUser'));
const MemberDetail = React.lazy(() => import('./features/team/MemberDetail'));
const Groups = React.lazy(() => import('./features/team/Groups'));
const GroupDetail = React.lazy(() => import('./features/team/GroupDetail'));
const Roles = React.lazy(() => import('./features/permissions/Roles'));
const Audit = React.lazy(() => import('./features/activity/Audit'));
const TillHistory = React.lazy(() => import('./features/activity/till/TillHistory'));
const Notifications = React.lazy(() => import('./features/notifications/Notifications'));

const ThemeCustomizer = React.lazy(() => import('./features/extras/Theme'));
const HelpCenter = React.lazy(() => import('./features/extras/HelpCenter'));

const fallback = (
  <div className="flex min-h-48 items-center justify-center">
    <Spinner size={32} />
  </div>
);

const wrap = (children: React.ReactNode) => <Suspense fallback={fallback}>{children}</Suspense>;

const rootRoute = createRootRoute({
  component: () => (
    <ErrorBoundary>
      <Outlet />
    </ErrorBoundary>
  ),
  notFoundComponent: NoMatch,
});

const businessRoute = createRoute({
  getParentRoute: () => rootRoute,
  id: 'business',
  component: BusinessRoute,
});

const dashboardRoute = createRoute({
  getParentRoute: () => businessRoute,
  path: '/',
  component: () => wrap(<Home />),
});

const automationsRoute = createRoute({
  getParentRoute: () => businessRoute,
  path: '/automations',
  component: () =>
    wrap(
      <AppFlagGuard flag={FLAG_KEYS.APP_CRM}>
        <Automations />
      </AppFlagGuard>
    ),
});
// Webhooks live beside automations; there is no separate developer page.
const automationWebhooksRoute = createRoute({
  getParentRoute: () => businessRoute,
  path: '/automations/webhooks',
  beforeLoad: requireDashManagement,
  component: () => wrap(<Webhooks />),
});
const webhooksRedirectRoute = createRoute({
  getParentRoute: () => businessRoute,
  path: '/webhooks',
  component: () => <Navigate to="/automations/webhooks" replace />,
});
const automationBuilderRoute = createRoute({
  getParentRoute: () => businessRoute,
  path: '/automations/new',
  validateSearch: z.object({ id: z.number().int().positive().optional().catch(undefined) }),
  component: () =>
    wrap(
      <AppFlagGuard flag={FLAG_KEYS.APP_CRM}>
        <AutomationBuilder key={automationBuilderRoute.useSearch().id ?? 'new'} />
      </AppFlagGuard>
    ),
});

const menusRoute = createRoute({
  getParentRoute: () => businessRoute,
  path: '/menus',
  component: () => wrap(<MenuOverviewPage />),
});

const menuItemsRoute = createRoute({
  getParentRoute: () => businessRoute,
  path: '/menus/items',
  component: () => wrap(<Menu />),
});

const menuStudioRoute = createRoute({
  getParentRoute: () => businessRoute,
  path: '/menus/studio',
  component: () => wrap(<Design />),
});

const menuPagesRoute = createRoute({
  getParentRoute: () => businessRoute,
  path: '/menus/pages',
  component: () => wrap(<MenuPagesPage />),
});

const menuReviewsRoute = createRoute({
  getParentRoute: () => businessRoute,
  path: '/menus/reviews',
  component: () => wrap(<MenuReviewsPage />),
});

const menuPromosRoute = createRoute({
  getParentRoute: () => businessRoute,
  path: '/menus/promos',
  component: () => wrap(<MenuPromosPage />),
});

const menuQrCodesRoute = createRoute({
  getParentRoute: () => businessRoute,
  path: '/menus/qr-codes',
  component: () => wrap(<QrCodes />),
});

const menuQrCodeCreateRoute = createRoute({
  getParentRoute: () => businessRoute,
  path: '/menus/qr-codes/create',
  component: () => wrap(<QrCode />),
});

const menuAnalyticsRoute = createRoute({
  getParentRoute: () => businessRoute,
  path: '/menus/analytics',
  component: () => wrap(<MenuAnalyticsPage />),
});

const menuSettingsRoute = createRoute({
  getParentRoute: () => businessRoute,
  path: '/menus/settings',
  component: () => wrap(<MenuSettingsPage />),
});

const menuRoute = createRoute({
  getParentRoute: () => businessRoute,
  path: '/menu',
  component: () => <Navigate to="/menus/items" replace />,
});

const createItemRoute = createRoute({
  getParentRoute: () => businessRoute,
  path: '/create-item',
  validateSearch: (search: Record<string, unknown>) => {
    const normalize = (value: unknown): string | undefined => {
      if (typeof value === 'number' && Number.isFinite(value)) return String(value);
      if (typeof value !== 'string') return undefined;
      const trimmed = value.trim();
      return trimmed || undefined;
    };
    const itemId = normalize(search.itemId);
    const categoryId = normalize(search.categoryId);
    return {
      ...(itemId ? { itemId } : {}),
      ...(categoryId ? { categoryId } : {}),
    };
  },
  component: () => wrap(<CreateItem />),
});

const createBannerRoute = createRoute({
  getParentRoute: () => businessRoute,
  path: '/create-banner',
  component: () => wrap(<CreateBanner />),
});

const ordersRoute = createRoute({
  getParentRoute: () => businessRoute,
  path: '/orders',
  component: () => wrap(<Orders />),
});

const qrCodesRoute = createRoute({
  getParentRoute: () => businessRoute,
  path: '/qr-codes',
  component: () => <Navigate to="/menus/qr-codes" replace />,
});

const qrCodeCreateRoute = createRoute({
  getParentRoute: () => businessRoute,
  path: '/qr-codes/create',
  component: () => <Navigate to="/menus/qr-codes/create" replace />,
});

const designRoute = createRoute({
  getParentRoute: () => businessRoute,
  path: '/design',
  component: () => <Navigate to="/menus/studio" replace />,
});

const chatRoute = createRoute({
  getParentRoute: () => businessRoute,
  path: '/chat',
  component: () => <Navigate to="/caret" replace />,
});

const caretRoute = createRoute({
  getParentRoute: () => businessRoute,
  path: '/caret',
  component: () => wrap(<CaretWorkspace />),
});

const teamRoute = createRoute({
  getParentRoute: () => businessRoute,
  path: '/team',
  component: () => wrap(<Team />),
});

const teamInviteRoute = createRoute({
  getParentRoute: () => businessRoute,
  path: '/team/invite',
  component: () => wrap(<InviteUser />),
});

const teamGroupsRoute = createRoute({
  getParentRoute: () => businessRoute,
  path: '/team/groups',
  validateSearch: z.object({
    create: z.literal(1).optional().catch(undefined),
  }),
  component: () => wrap(<Groups />),
});

const teamGroupNewRoute = createRoute({
  getParentRoute: () => businessRoute,
  path: '/team/groups/new',
  component: () => <Navigate to="/team/groups" search={{ create: 1 }} replace />,
});

const teamGroupDetailRoute = createRoute({
  getParentRoute: () => businessRoute,
  path: '/team/groups/$id',
  component: () => wrap(<GroupDetail />),
});

const teamMemberDetailRoute = createRoute({
  getParentRoute: () => businessRoute,
  path: '/team/$id',
  component: () => wrap(<MemberDetail />),
});

const rolesRoute = createRoute({
  getParentRoute: () => businessRoute,
  path: '/roles',
  validateSearch: z.object({
    create: z.literal(1).optional().catch(undefined),
  }),
  beforeLoad: requireDashManagement,
  component: () => wrap(<Roles />),
});

const auditRoute = createRoute({
  getParentRoute: () => businessRoute,
  path: '/audit',
  // BusinessRoute hydrates the user and checks hub:audit:view before rendering its outlet.
  component: function AuditRoute() {
    const user = useUserStore((state) => state.user);
    return canManageDash(user) ? wrap(<Audit />) : <Navigate to="/" replace />;
  },
});
// Not for Dash managers only: a location's manager may read its History.
const tillHistoryRoute = createRoute({
  getParentRoute: () => businessRoute,
  path: '/audit/till',
  validateSearch: tillHistorySearchSchema,
  component: () =>
    wrap(
      <AppFlagGuard flag={FLAG_KEYS.APP_POS_REGISTER}>
        <TillHistory />
      </AppFlagGuard>
    ),
});

const notificationsRoute = createRoute({
  getParentRoute: () => businessRoute,
  path: '/notifications',
  validateSearch: notificationsSearchSchema,
  component: () => wrap(<Notifications />),
});

const notificationsSettingsRedirectRoute = createRoute({
  getParentRoute: () => businessRoute,
  path: '/notifications/settings',
  component: () => <Navigate to="/settings/notifications" replace />,
});

const accountRedirectRoute = createRoute({
  getParentRoute: () => businessRoute,
  path: '/account',
  component: () => <Navigate to="/settings" replace />,
});

const billingRedirectRoute = createRoute({
  getParentRoute: () => businessRoute,
  path: '/billing',
  component: () => <Navigate to="/settings/billing" replace />,
});

const themeRoute = createRoute({
  getParentRoute: () => businessRoute,
  path: '/theme',
  component: () => wrap(<ThemeCustomizer />),
});

const helpRoute = createRoute({
  getParentRoute: () => businessRoute,
  path: '/help',
  component: () => wrap(<HelpCenter />),
});

const extensionsRoute = createRoute({
  getParentRoute: () => businessRoute,
  path: '/extensions',
  component: () => wrap(<Extensions />),
});

const storeRoute = createRoute({
  getParentRoute: () => businessRoute,
  path: '/store',
  component: () => <Navigate to="/extensions" replace />,
});

const integrationsRoute = createRoute({
  getParentRoute: () => businessRoute,
  path: '/integrations',
  component: () => <Navigate to="/extensions" replace />,
});

const standalonePosRoute = createRoute({
  getParentRoute: () => rootRoute,
  path: '/pos',
  beforeLoad: ({ location }) => {
    const target = new URL(resolveAppUrl('pos'));
    target.search = location.searchStr;
    target.hash = location.hash;
    throw redirect({ href: target.href });
  },
});
const standalonePosDeepLinkRoute = createRoute({
  getParentRoute: () => rootRoute,
  path: '/pos/$',
  beforeLoad: ({ location }) => {
    const target = new URL(resolveAppUrl('pos'));
    target.pathname = location.pathname.slice('/pos'.length);
    target.search = location.searchStr;
    target.hash = location.hash;
    throw redirect({ href: target.href });
  },
});
const standalonePosSettingsRoute = createRoute({
  getParentRoute: () => rootRoute,
  path: '/settings/pos',
  beforeLoad: () => {
    throw redirect({ href: new URL('/settings', resolveAppUrl('pos')).href });
  },
});

function buildPortalRouteTree() {
  return rootRoute.addChildren([
    businessRoute.addChildren([
      createInsightsRoutes(businessRoute),
      createFlowRoutes(businessRoute),
      createCrmRoutes(businessRoute),
      createErpRoutes(businessRoute),
      createFinanceRoutes(businessRoute),
      createHrRoutes(businessRoute),
      createRecruitRoutes(businessRoute),
      dashboardRoute,
      automationsRoute,
      automationWebhooksRoute,
      webhooksRedirectRoute,
      automationBuilderRoute,
      menusRoute,
      menuItemsRoute,
      menuStudioRoute,
      menuPagesRoute,
      menuReviewsRoute,
      menuPromosRoute,
      menuQrCodesRoute,
      menuQrCodeCreateRoute,
      menuAnalyticsRoute,
      menuSettingsRoute,
      menuRoute,
      createItemRoute,
      createBannerRoute,
      ordersRoute,
      qrCodesRoute,
      qrCodeCreateRoute,
      designRoute,
      chatRoute,
      caretRoute,
      teamRoute,
      teamInviteRoute,
      teamGroupsRoute,
      teamGroupNewRoute,
      teamGroupDetailRoute,
      teamMemberDetailRoute,
      rolesRoute,
      auditRoute,
      tillHistoryRoute,
      notificationsRoute,
      notificationsSettingsRedirectRoute,
      accountRedirectRoute,
      billingRedirectRoute,
      themeRoute,
      helpRoute,
      extensionsRoute,
      storeRoute,
      integrationsRoute,
      ...createSettingsRoutes(businessRoute, openInSettingsModal),
    ]),
    standalonePosRoute,
    standalonePosDeepLinkRoute,
    standalonePosSettingsRoute,
    ...createPublicMenuRoutes(rootRoute),
  ]);
}

function buildTenantRouteTree() {
  return rootRoute.addChildren([
    ...createTenantMenuRoutes(rootRoute),
    ...createPublicMenuRoutes(rootRoute),
  ]);
}

// Mount only the public storefront routes on tenant subdomains (`<slug>.rtylr.com`)
// and custom domains so Portal admin screens are never reachable there.
// Only call `rootRoute.addChildren` once — TanStack Router mutates `rootRoute.children`.
const activeRouteTree = isTenantMenuHost()
  ? (buildTenantRouteTree() as unknown as ReturnType<typeof buildPortalRouteTree>)
  : buildPortalRouteTree();

export const router = createRouter({
  defaultPendingComponent: FullScreenLoader,
  defaultPendingMs: 0,
  defaultPendingMinMs: 0,
  routeTree: activeRouteTree,
  defaultNotFoundComponent: NoMatch,
});

declare module '@tanstack/react-router' {
  interface Register {
    router: typeof router;
  }
}
