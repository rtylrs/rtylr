import { Outlet, useRouterState } from '@tanstack/react-router';
import { useEffect, useState } from 'react';
import { useTranslation } from 'react-i18next';
import { resolveAppUrl, resolveAuthUrl } from '@voxire/config';
import { capturePinnedBusinessId } from '@voxire/api';
import { parseEffectiveAccess } from '@voxire/auth';
import { hasEffectiveAppAccess } from '@voxire/permissions';
import CreateBusinessOnboarding from '../../features/onboarding/CreateBusinessOnboarding';
import { useUserStore, type StoredUser } from '../stores/userStore';
import { useConfigStore } from '../stores/configStore';
import { accessClient, userClient } from '../lib/clients';
import { loadBusinessConfig } from '../services/loadBusinessConfig';
import { forgetPreviousPerson, keepsAnotherPerson } from '../services/previousPerson';
import { useBusinessFavicon } from '../hooks/useBusinessFavicon';
import { canAccessPortalPath } from './canAccessPortalPath';
import PortalShell from '../../shell/PortalShell';
import { Link } from '@tanstack/react-router';
import { FirstLoginAvatarPrompt } from '../avatar/FirstLoginAvatarPrompt';

function HrAccessRequest(): React.JSX.Element {
  const { t } = useTranslation();
  const [state, setState] = useState<'idle' | 'pending' | 'sent' | 'failed'>('idle');
  const request = async () => {
    setState('pending');
    try {
      await accessClient.requestAccess({ app: 'hr', roleIds: [], scopes: [] });
      setState('sent');
    } catch {
      setState('failed');
    }
  };
  return (
    <div aria-live="polite">
      {state === 'failed' && <p>{t('common.portal.requestFailed')}</p>}
      <button type="button" disabled={state === 'pending' || state === 'sent'} onClick={request}>
        {t(state === 'sent' ? 'common.accessRequested' : 'common.requestAccess')}
      </button>
    </div>
  );
}

const getCookieToken = (): string | null => {
  const raw = document.cookie
    .split(';')
    .map((c) => c.trim())
    .find((c) => c.startsWith('token='))
    ?.slice('token='.length);
  if (!raw) return null;
  try {
    return decodeURIComponent(raw);
  } catch {
    return raw;
  }
};

function MFAAccessGate({ enrollmentRequired }: { enrollmentRequired: boolean }): React.JSX.Element {
  const { t } = useTranslation('common');

  return (
    <div
      className="flex min-h-screen items-center justify-center p-6"
      style={{ background: 'var(--dash-bg)' }}
    >
      <main
        className="w-full max-w-md rounded-2xl border p-6 text-center shadow-sm"
        style={{ background: 'var(--dash-surface)', borderColor: 'var(--dash-border)' }}
      >
        <h1 className="text-xl font-semibold" style={{ color: 'var(--dash-text)' }}>
          {enrollmentRequired
            ? t('common.mfaGate.enrollmentTitle')
            : t('common.mfaGate.verificationTitle')}
        </h1>
        <p className="mt-2 text-sm" style={{ color: 'var(--dash-text-muted)' }}>
          {enrollmentRequired
            ? t('common.mfaGate.enrollmentDescription')
            : t('common.mfaGate.verificationDescription')}
        </p>
        <a
          href={new URL('/security', resolveAppUrl('dash')).href}
          className="mt-5 inline-flex min-h-11 items-center justify-center rounded-lg px-4 text-sm font-semibold"
          style={{ background: 'var(--accent)', color: 'var(--dash-on-accent)' }}
        >
          {enrollmentRequired
            ? t('common.mfaGate.openSetup')
            : t('common.mfaGate.openVerification')}
        </a>
      </main>
    </div>
  );
}

/**
 * A signed-in page served outside the Portal (Rennili's staff board): the same
 * account, business and access checks, without the Portal shell around it.
 */
export interface StandaloneSurface {
  /** The Portal path this page stands for, used for access checks and for the
   * sign-in app's `returnTo`, which only returns to the Portal origin. */
  portalPath: (pathname: string) => string;
  shell: (page: React.ReactNode) => React.ReactNode;
  /** Where a signed-out visitor goes instead of the sign-in page, or null for sign-in. */
  signedOutUrl?: (pathname: string, search: string) => string | null;
}

function currentReturnPath(standalone?: StandaloneSurface): string {
  const { pathname, search, hash } = window.location;
  return standalone ? standalone.portalPath(pathname) + search : pathname + search + hash;
}

function BusinessRoute({
  standalone,
}: { standalone?: StandaloneSurface } = {}): React.JSX.Element | null {
  const { t } = useTranslation();
  const token = getCookieToken();
  const { user, setUser, setToken } = useUserStore();
  const logoUrl = useConfigStore((s) => s.websiteData?.logoUrl as string | undefined);
  const [loading, setLoading] = useState(true);
  const [authLoadFailed, setAuthLoadFailed] = useState(false);
  const [reloadCount, setReloadCount] = useState(0);
  const unknownHrPage = useRouterState({
    select: (s) => s.matches[s.matches.length - 1]?.routeId.endsWith('/hr/$'),
  });
  const pathname = useRouterState({ select: (s) => s.location.pathname });

  // Rennili keeps its own icon on the staff pages.
  useBusinessFavicon(standalone ? undefined : logoUrl);

  useEffect(() => {
    if (!token) {
      const elsewhere = standalone?.signedOutUrl?.(
        window.location.pathname,
        window.location.search
      );
      if (elsewhere) {
        window.location.href = elsewhere;
        return;
      }
      const login = new URL(resolveAuthUrl());
      login.searchParams.set('redirect', 'dash');
      login.searchParams.set('returnTo', currentReturnPath(standalone));
      window.location.href = login.href;
      return;
    }

    setLoading(true);
    if (keepsAnotherPerson(token)) {
      void forgetPreviousPerson();
      return;
    }

    capturePinnedBusinessId(token);
    setToken(token);
    setAuthLoadFailed(false);
    let leaving = false;
    let active = true;
    const current = () => active && token === getCookieToken();

    userClient
      .getMe({})
      .catch(async (error: unknown) => {
        const status =
          error && typeof error === 'object' && 'statusCode' in error ? error.statusCode : null;
        if (status !== 502 && status !== 503 && status !== 504) throw error;
        await new Promise((resolve) => setTimeout(resolve, 350));
        if (!current()) throw error;
        return userClient.getMe({});
      })
      .then((res) => {
        if (!current()) {
          if (active) setReloadCount((count) => count + 1);
          return;
        }
        // Nothing past /users/me answers an account whose email is
        // unverified, so it goes back to the sign-in app's verification screen.
        if (res.provisioningStatus?.emailVerified === false) {
          leaving = true;
          const verify = new URL('/verify', resolveAuthUrl());
          if (res.email) verify.searchParams.set('email', res.email);
          verify.searchParams.set('redirect', 'dash');
          verify.searchParams.set('returnTo', currentReturnPath(standalone));
          window.location.href = verify.href;
          return;
        }
        const effectiveAccess = parseEffectiveAccess(res.effectiveAccess);
        if (Number(res.businessId ?? 0) > 0 && !effectiveAccess) {
          throw new Error('Account authorization is unavailable');
        }
        setUser({
          ...res,
          effectiveAccess: effectiveAccess ?? undefined,
          provisioningStatus: res.provisioningStatus
            ? {
                mode: res.provisioningStatus.mode ?? 'invitation',
                state: res.provisioningStatus.state ?? 'pending_activation',
                emailVerified: res.provisioningStatus.emailVerified ?? false,
                passwordChangeRequired: res.provisioningStatus.passwordChangeRequired ?? false,
                mfaRequired: res.provisioningStatus.mfaRequired ?? false,
                mfaEnrolled: res.provisioningStatus.mfaEnrolled ?? false,
                mfaVerified: res.provisioningStatus.mfaVerified ?? false,
                recoveryAvailable: res.provisioningStatus.recoveryAvailable ?? false,
              }
            : undefined,
        } as StoredUser);
        void loadBusinessConfig(res.businessId);
      })
      .catch(() => {
        if (!active) return;
        if (current()) setAuthLoadFailed(true);
        else setReloadCount((count) => count + 1);
      })
      .finally(() => {
        if (current() && !leaving) setLoading(false);
      });
    return () => {
      active = false;
    };
  }, [token, standalone, reloadCount, setToken, setUser]);

  if (!token) return null;

  if (loading) {
    return (
      <div
        style={{
          height: '100vh',
          display: 'flex',
          alignItems: 'center',
          justifyContent: 'center',
          background: 'var(--dash-bg, #fff)',
        }}
      >
        <div
          style={{
            width: 24,
            height: 24,
            border: '2px solid #e5e5e5',
            borderTopColor: '#4583C4',
            borderRadius: '50%',
            animation: 'spin 0.6s linear infinite',
          }}
        />
        <style>{`@keyframes spin { to { transform: rotate(360deg) } }`}</style>
      </div>
    );
  }

  if (authLoadFailed || !user) {
    return (
      <main role="alert" style={{ maxWidth: 480, margin: '15vh auto', padding: 24 }}>
        <h1>{t('common.accountLoad.title')}</h1>
        <p>{t('common.accountLoad.description')}</p>
        <button type="button" onClick={() => setReloadCount((count) => count + 1)}>
          {t('common.refresh')}
        </button>
      </main>
    );
  }

  // Freshly-registered owners have no business yet (registration no longer
  // auto-creates one). Gate them into onboarding to create their first business
  // before anything else loads.
  // businessId arrives over the wire as an int64-string (e.g. "0"), so it must
  // be parsed with Number() before a truthiness check - a bare cast leaves it
  // a non-empty string, and `!"0"` is false.
  const currentBusinessId = Number(user?.businessId ?? 0);
  if (user && !currentBusinessId) {
    return <CreateBusinessOnboarding />;
  }

  const provisioningStatus = user?.provisioningStatus;
  if (
    user &&
    provisioningStatus?.mfaRequired &&
    !provisioningStatus.mfaVerified &&
    pathname !== '/security'
  ) {
    return <MFAAccessGate enrollmentRequired={!provisioningStatus.mfaEnrolled} />;
  }

  const portalPath = standalone ? standalone.portalPath(pathname) : pathname;
  const page = unknownHrPage ? (
    <section role="alert" className="portal-access-denied">
      <h1>{t('common.portal.pageMissing')}</h1>
      <Link to="/">{t('common.portal.backHome')}</Link>
    </section>
  ) : canAccessPortalPath(user, portalPath) ? (
    <Outlet />
  ) : (
    <section role="alert" className="portal-access-denied">
      <h1>{t('common.portal.accessDeniedTitle')}</h1>
      <p>{t('common.portal.accessDeniedDescription')}</p>
      {(portalPath === '/hr' || portalPath.startsWith('/hr/')) &&
        !hasEffectiveAppAccess(user?.effectiveAccess, 'hr') && (
          <HrAccessRequest key={user?.businessId} />
        )}
      <Link to="/">{t('common.portal.backHome')}</Link>
    </section>
  );

  if (standalone) return <>{standalone.shell(page)}</>;

  return (
    <PortalShell>
      {page}
      <FirstLoginAvatarPrompt />
    </PortalShell>
  );
}

export { BusinessRoute };
