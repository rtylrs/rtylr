import React, { useEffect, Suspense, useRef, useState } from 'react';
import { Navigate, Route, Routes, useLocation } from 'react-router-dom';
import { AppFlagGuard, FLAG_KEYS } from '@voxire/config';
import { loadPOSSettings } from './shared/services/settings/loadPOSSettings';
import { ErrorBoundary, Spinner } from '@voxire/ui';
import AppRoutes from './routes/AppRoutes';
import NoMatch from './features/extras/NoMatch';
import {
  useUserStore,
  useEmployeeSessionStore,
  useCartStore,
  useTerminalContextStore,
  useSettingsStore,
} from './shared/stores';
import { resolveAuthUrl } from './shared/services/server/serverConfig';
import PinLogin from './features/login';
import LocationSelect from './features/login/LocationSelect';
import RegisterSessionGate from './features/open-session/RegisterSessionGate';
import CommandPalette from './shared/components/CommandPalette';
import HelpOverlay from './shared/components/HelpOverlay';
import {
  useKeyboardShortcuts,
  useAutoLogout,
  usePinSignInExpiry,
  useOnlineStatus,
  useStockAlerts,
} from './shared/hooks';
import { restoreUserSessionFromCookie } from './shared/services/auth/sessionRestore';
import { endPreviousPersonSession } from './shared/services/auth/previousPerson';
import { useCloseCountNotices } from './features/close-session/useCloseCountNotices';
import { useOfflineQueueAutoSync } from './features/offline-queue/useOfflineQueueAutoSync';
import NotStoredBanner from './features/offline-queue/NotStoredBanner';
import { useQueueWarnings } from './features/offline-queue/useQueueWarnings';
import { reportReactError } from './shared/services/observability/appErrors';
import { useTerminalHeartbeat } from './shared/services/terminal/useTerminalHeartbeat';
import { buildCartContext } from './shared/services/terminal/cartContext';
import { getCookie } from './shared/services/api/cookies';
import { capturePinnedBusinessId } from '@voxire/api';
import { BusinessMismatchPrompt } from './shared/components/BusinessMismatchPrompt';
import { LegacyQuarantineBanner } from './shared/components/LegacyQuarantineBanner';
import { useTokenBusinessWatcher } from './shared/hooks/useTokenBusinessWatcher';
import { useSignOutSync } from './shared/hooks/useSignOutSync';
import {
  hydratePosBusinessStores,
  hydratePosLocationStores,
} from './shared/services/storage/tenantHydration';
import { runDesktopAutoUpdater } from './shared/services/desktop/autoUpdater';
import {
  businessAddress,
  businessContactPhone,
  businessDisplayName,
} from './shared/stores/userStore';

// Single shared cookie parser (the App.tsx copy broke on '='-padded JWTs
// and skipped decoding).
const getTokenFromCookie = (): string | null => getCookie('token');

const AppInner = (): React.JSX.Element => {
  useKeyboardShortcuts();
  useAutoLogout();
  usePinSignInExpiry();
  useOnlineStatus();
  useOfflineQueueAutoSync();
  useCloseCountNotices();
  useTerminalHeartbeat(true);
  useStockAlerts();
  const location = useLocation();
  const features = useSettingsStore((s) => s.features);
  return (
    <Suspense fallback={null}>
      <LegacyQuarantineBanner />
      <AppFlagGuard flag={FLAG_KEYS.APP_POS}>
        <RegisterSessionGate>
          <Routes key={location.pathname} location={location}>
            {AppRoutes.map((route, index) => (
              <Route
                key={index}
                path={route.path}
                element={
                  route.feature && !features[route.feature] ? (
                    <Navigate to="/" replace />
                  ) : (
                    route.element
                  )
                }
              />
            ))}
            <Route path="*" element={<NoMatch />} />
          </Routes>
        </RegisterSessionGate>
      </AppFlagGuard>
      <CommandPalette />
      <HelpOverlay />
    </Suspense>
  );
};

const AppShell = (): React.JSX.Element => {
  const [settingsReady, setSettingsReady] = useState(false);
  const [settingsError, setSettingsError] = useState<Error | null>(null);
  const [hydratedBusinessId, setHydratedBusinessId] = useState<string | null>(null);
  const [locationHydratedKey, setLocationHydratedKey] = useState<string | null>(null);
  const { token, setToken, getUserInfo } = useUserStore();
  const businessId = useUserStore((s) => s.businessId);
  const userBusinessProfile = useUserStore((s) => s.businessProfile);
  const { isActive, employee, endSession } = useEmployeeSessionStore();
  const setContext = useCartStore((s) => s.setContext);
  const setBusiness = useSettingsStore((s) => s.setBusiness);
  const { locationId, terminalId, setTerminalContext, syncBusinessContext } =
    useTerminalContextStore();
  const hasRestoredSession = useRef(false);

  useTokenBusinessWatcher();
  useQueueWarnings();
  useSignOutSync(hydratedBusinessId);

  useEffect(() => {
    runDesktopAutoUpdater();
  }, []);

  useEffect(() => {
    if (hasRestoredSession.current) return;
    hasRestoredSession.current = true;

    let active = true;
    const cookieToken = getTokenFromCookie();
    const pinnedBusinessId = capturePinnedBusinessId(cookieToken ?? token);

    const start = async (): Promise<void> => {
      if (pinnedBusinessId) {
        await hydratePosBusinessStores(pinnedBusinessId);
        endPreviousPersonSession(cookieToken ?? token);
        if (active) {
          setHydratedBusinessId(pinnedBusinessId);
        }
      }
      if (!active) return;
      restoreUserSessionFromCookie({
        cookieToken,
        storeToken: token,
        setToken,
        getUserInfo,
        redirectToAuth: () => {
          window.location.href = `${resolveAuthUrl()}?redirect=pos`;
        },
      });
    };

    void start();
    return () => {
      active = false;
    };
  }, [getUserInfo, setToken, token]);

  useEffect(() => {
    if (!hydratedBusinessId) return;
    let active = true;
    if (!locationId) {
      setLocationHydratedKey(null);
      void hydratePosLocationStores(hydratedBusinessId, null);
      return;
    }
    const targetKey = `${hydratedBusinessId}:${locationId}`;
    void hydratePosLocationStores(hydratedBusinessId, locationId).then(() => {
      if (active) {
        setLocationHydratedKey(targetKey);
      }
    });
    return () => {
      active = false;
    };
  }, [hydratedBusinessId, locationId]);

  useEffect(() => {
    if (!hydratedBusinessId) return;
    const name = businessDisplayName(userBusinessProfile);
    if (!name) return;

    setBusiness({
      name,
      address: businessAddress(userBusinessProfile) ?? '',
      phone: businessContactPhone(userBusinessProfile) ?? '',
    });
  }, [hydratedBusinessId, setBusiness, userBusinessProfile]);

  const effectiveToken = token ?? getTokenFromCookie();

  useEffect(() => {
    if (!hydratedBusinessId) return;
    if (!effectiveToken) return;

    let active = true;
    setSettingsReady(false);
    setSettingsError(null);
    void loadPOSSettings(() => active)
      .then(() => {
        if (active) setSettingsReady(true);
      })
      .catch((error: unknown) => {
        if (!active) return;
        setSettingsError(
          error instanceof Error ? error : new Error('Could not load terminal configuration')
        );
      });
    return () => {
      active = false;
    };
  }, [effectiveToken, hydratedBusinessId]);

  useEffect(() => {
    if (!hydratedBusinessId || !businessId) return;
    const switchedWorkspace = syncBusinessContext(businessId);
    if (switchedWorkspace) {
      endSession();
    }
  }, [businessId, endSession, hydratedBusinessId, syncBusinessContext]);

  useEffect(() => {
    if (!hydratedBusinessId || !locationId || !terminalId || !isActive || !employee) return;
    if (locationHydratedKey !== `${hydratedBusinessId}:${locationId}`) return;

    const context = buildCartContext(locationId, terminalId, employee.id);
    if (!context) {
      endSession();
      return;
    }

    setContext(context.branchId, context.terminalId, context.employeeId);
  }, [employee, endSession, hydratedBusinessId, isActive, locationHydratedKey, locationId, setContext, terminalId]);

  if (settingsError) throw settingsError;
  if ((token || getTokenFromCookie()) && (!hydratedBusinessId || !settingsReady))
    return (
      <div className="flex min-h-48 items-center justify-center">
        <Spinner />
      </div>
    );

  // No location/terminal selected → show LocationSelect.
  if (!locationId || !terminalId) {
    return (
      <LocationSelect
        onComplete={(locId, termId) => {
          // A PIN sign-in names its register, so another register needs a new one.
          endSession();
          setTerminalContext(locId, termId, businessId ?? hydratedBusinessId);
        }}
      />
    );
  }

  if (hydratedBusinessId && locationHydratedKey !== `${hydratedBusinessId}:${locationId}`) {
    return (
      <div className="flex min-h-48 items-center justify-center">
        <Spinner />
      </div>
    );
  }

  // Step 2: Location + terminal set but no employee session → show PinLogin
  if (!isActive) {
    return (
      <>
        <NotStoredBanner />
        <PinLogin />
      </>
    );
  }

  // Step 3: Everything ready → main POS app
  return <AppInner />;
};

const App = (): React.JSX.Element => (
  <ErrorBoundary onError={reportReactError}>
    <BusinessMismatchPrompt />
    <AppShell />
  </ErrorBoundary>
);

export default App;
