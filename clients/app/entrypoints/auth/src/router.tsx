import React, { Suspense } from 'react';
import {
  createRootRoute,
  createRoute,
  createRouter,
  defaultParseSearch,
  defaultStringifySearch,
  Outlet,
  useRouterState,
} from '@tanstack/react-router';
import { FullScreenLoader } from '../../../src/shared/components/FullScreenLoader';
import { ErrorBoundary } from '@voxire/ui';
import { AnimatedRoutes } from '@voxire/components';
import Public from './layouts/Public/public';
import Login from './features/login/Login';

const Register = React.lazy(() => import('./features/register/Register'));
const ResetPassword = React.lazy(() => import('./features/reset-password/ResetPassword'));
const ResetPasswordConfirm = React.lazy(
  () => import('./features/reset-password/ResetPasswordConfirm')
);
const Callback = React.lazy(() => import('./features/callback/Callback'));
const EmailVerification = React.lazy(
  () => import('./features/email-verification/EmailVerification')
);
const VerifyEmail = React.lazy(() => import('./features/email-verification/VerifyEmail'));
const InviteAccept = React.lazy(() => import('./features/invite/InviteAccept'));
const OAuthConsent = React.lazy(() => import('./features/oauth/OAuthConsent'));

const NotFound = React.lazy(() => import('./features/not-found/NotFound'));

const rootRoute = createRootRoute({
  component: () => (
    <ErrorBoundary>
      <Outlet />
    </ErrorBoundary>
  ),
});

function PublicLayout(): React.JSX.Element {
  const pathname = useRouterState({ select: (state) => state.location.pathname });

  return (
    <Public hasHeader={false} hasPadding={false}>
      {/* The exiting route also renders the new Outlet. Mount the sign-in form
          just once so the exit animation cannot discard early input. */}
      {pathname === '/' || pathname === '/login' ? (
        <Outlet />
      ) : (
        <AnimatedRoutes animationKey={pathname}>
          <Outlet />
        </AnimatedRoutes>
      )}
    </Public>
  );
}

const publicLayoutRoute = createRoute({
  getParentRoute: () => rootRoute,
  id: 'public-layout',
  component: PublicLayout,
});

const indexRoute = createRoute({
  getParentRoute: () => publicLayoutRoute,
  path: '/',
  component: Login,
});

const loginRoute = createRoute({
  getParentRoute: () => publicLayoutRoute,
  path: '/login',
  component: Login,
});

const registerRoute = createRoute({
  getParentRoute: () => publicLayoutRoute,
  path: '/register',
  component: () => (
    <Suspense fallback={<FullScreenLoader />}>
      <Register />
    </Suspense>
  ),
});

const passwordResetRoute = createRoute({
  getParentRoute: () => publicLayoutRoute,
  path: '/password-reset',
  component: () => (
    <Suspense fallback={<FullScreenLoader />}>
      <ResetPassword />
    </Suspense>
  ),
});

const passwordResetConfirmRoute = createRoute({
  getParentRoute: () => publicLayoutRoute,
  path: '/password-reset/confirm',
  component: () => (
    <Suspense fallback={<FullScreenLoader />}>
      <ResetPasswordConfirm />
    </Suspense>
  ),
});

const callbackRoute = createRoute({
  getParentRoute: () => publicLayoutRoute,
  path: '/callback',
  component: () => (
    <Suspense fallback={<FullScreenLoader />}>
      <Callback />
    </Suspense>
  ),
});

const verifyTokenRoute = createRoute({
  getParentRoute: () => publicLayoutRoute,
  path: '/verify/$token',
  component: () => (
    <Suspense fallback={<FullScreenLoader />}>
      <EmailVerification />
    </Suspense>
  ),
});

const verifyRoute = createRoute({
  getParentRoute: () => publicLayoutRoute,
  path: '/verify',
  component: () => (
    <Suspense fallback={<FullScreenLoader />}>
      <VerifyEmail />
    </Suspense>
  ),
});

const inviteRoute = createRoute({
  getParentRoute: () => publicLayoutRoute,
  path: '/invite/$token',
  component: () => (
    <Suspense fallback={<FullScreenLoader />}>
      <InviteAccept />
    </Suspense>
  ),
});

const oauthRoute = createRoute({
  getParentRoute: () => publicLayoutRoute,
  path: '/oauth',
  component: () => (
    <Suspense fallback={<FullScreenLoader />}>
      <OAuthConsent />
    </Suspense>
  ),
});

const routeTree = rootRoute.addChildren([
  publicLayoutRoute.addChildren([
    indexRoute,
    loginRoute,
    registerRoute,
    passwordResetRoute,
    passwordResetConfirmRoute,
    callbackRoute,
    verifyTokenRoute,
    verifyRoute,
    inviteRoute,
    oauthRoute,
  ]),
]);

export const router = createRouter({
  defaultPendingComponent: FullScreenLoader,
  defaultPendingMs: 0,
  defaultPendingMinMs: 0,
  routeTree,
  // Verification tokens look like decimals. JSON parsing would round long IDs
  // and strip trailing zeros from the ten-digit code before the route sees it.
  parseSearch: (search) => {
    const parsed = defaultParseSearch(search);
    const token = new URLSearchParams(search).get('token');
    return token === null ? parsed : { ...parsed, token };
  },
  stringifySearch: (search) => {
    const { token, ...rest } = search;
    if (typeof token !== 'string') return defaultStringifySearch(search);
    const query = new URLSearchParams(defaultStringifySearch(rest));
    query.set('token', token);
    return `?${query.toString()}`;
  },
  defaultNotFoundComponent: () => (
    <Suspense fallback={<FullScreenLoader />}>
      <NotFound />
    </Suspense>
  ),
});

declare module '@tanstack/react-router' {
  interface Register {
    router: typeof router;
  }
}
