import { forgetDrawer, observeDrawerAccess } from './drawerAccess';
import React, { useEffect, useRef, useState, useSyncExternalStore } from 'react';
import { useTranslation } from 'react-i18next';
import { useLocation, useNavigate } from 'react-router-dom';
import { Loader2 } from 'lucide-react';
import { toast } from 'sonner';
import { useCashDrawerStore } from '../../shared/stores/cashDrawerStore';
import { useEmployeeSessionStore } from '../../shared/stores/employeeSessionStore';
import { useSessionCloseQueueStore } from '../../shared/stores/sessionCloseQueueStore';
import { useRegisterSessionStore } from '../../shared/stores/registerSessionStore';
import NotStoredBanner from '../offline-queue/NotStoredBanner';
import {
  closeIdentity,
  drawerOwner,
  subscribeCloseIdentity,
  trustedSessionId,
} from '../close-session/closeIdentity';
import { hasUnresolvedClose } from '../close-session/closeSessionWorkflow';
import { discoverRegister } from './registerDiscovery';
import { ALREADY_OPEN_TOAST } from './openSessionWorkflow';
import DrawerElsewhere from './DrawerElsewhere';
import OpenRegisterScreen from './index';

const SESSION_FREE_PATHS = new Set([
  '/day-summary',
  '/orders',
  '/offline',
  '/history',
  '/receipts',
  '/receipt',
  '/settings',
]);

function operatorKey() {
  return JSON.stringify([
    drawerOwner(),
    useEmployeeSessionStore.getState().employee?.operatorTokenExpiresAt,
  ]);
}

const RegisterSessionGate: React.FC<React.PropsWithChildren> = ({ children }) => {
  const owner = useSyncExternalStore(subscribeCloseIdentity, operatorKey);
  return <RegisterForOperator key={owner}>{children}</RegisterForOperator>;
};

const RegisterForOperator: React.FC<React.PropsWithChildren> = ({ children }) => {
  const { t } = useTranslation();
  const status = useRegisterSessionStore((s) => s.status);
  const active = useRegisterSessionStore((s) => s.activeSession);
  const openElsewhere = useRegisterSessionStore((s) => s.openElsewhere);
  const endSession = useEmployeeSessionStore((s) => s.endSession);
  const { pathname } = useLocation();
  const navigate = useNavigate();
  const queue = useSessionCloseQueueStore((s) => s.queue);
  const submittingOrigin = useRegisterSessionStore((s) => s.submittingOrigin);
  const direct = pathname === '/close-session' && submittingOrigin === closeIdentity();
  const outstanding = !direct && hasUnresolvedClose(trustedSessionId(), queue);
  const wasOutstanding = useRef(outstanding);
  const form = useRef(false);
  const [checking, setChecking] = useState(true);
  const [attempt, setAttempt] = useState(0);

  // "Your drawer" is not for whoever signs in next.
  useEffect(() => () => void toast.dismiss(ALREADY_OPEN_TOAST), []);

  useEffect(() => {
    const drawer = useCashDrawerStore.getState();
    if (outstanding && drawer.sessionId && hasUnresolvedClose(drawer.sessionId, queue)) {
      forgetDrawer(drawer.scope);
      useCashDrawerStore.setState({ opened: false, cashReadable: false });
    }
    if (wasOutstanding.current && !outstanding) {
      setChecking(true);
      setAttempt((n) => n + 1);
    }
    wasOutstanding.current = outstanding;
  }, [outstanding, active, queue]);

  useEffect(() => {
    form.current = pathname === '/close-session' && !checking && !outstanding && !!active;
  }, [pathname, checking, outstanding, active]);

  useEffect(() => {
    let mounted = true;
    const check = () => discoverRegister(() => mounted);
    void check().finally(() => {
      if (mounted) setChecking(false);
    });
    const recheck = () => {
      const id = trustedSessionId();
      // Keep the caller mounted while its direct close owns the reservation.
      if (form.current || (id && hasUnresolvedClose(id))) return;
      void check();
    };
    window.addEventListener('storage', observeDrawerAccess);
    window.addEventListener('online', recheck);
    window.addEventListener('focus', recheck);
    return () => {
      mounted = false;
      window.removeEventListener('storage', observeDrawerAccess);
      window.removeEventListener('online', recheck);
      window.removeEventListener('focus', recheck);
    };
  }, [attempt]);

  if (SESSION_FREE_PATHS.has(pathname)) return <>{children}</>;

  if (checking || (wasOutstanding.current && !outstanding)) {
    return (
      <div role="status" className="min-h-screen flex items-center justify-center bg-pos-bg">
        <Loader2 className="h-7 w-7 animate-spin text-pos-muted" />
        <span className="sr-only">{t('openSession.checking')}</span>
      </div>
    );
  }

  if (
    active &&
    (trustedSessionId() === active.id || (pathname === '/close-session' && form.current)) &&
    !outstanding
  ) {
    return <>{children}</>;
  }
  if (status === 'none' && drawerOwner() && !outstanding) {
    return (
      <>
        <NotStoredBanner />
        <OpenRegisterScreen />
      </>
    );
  }

  return (
    <>
      <NotStoredBanner />
      <div className="min-h-screen flex flex-col items-center justify-center gap-3 bg-pos-bg text-pos-text">
        <h1 className="text-lg font-bold">{t('register.title')}</h1>
        <p role="alert" className="max-w-sm px-4 text-center">
          {!outstanding && openElsewhere ? (
            <DrawerElsewhere key={openElsewhere} locationId={openElsewhere} />
          ) : (
            t(outstanding ? 'offlineQueue.sessionCloseEntry' : 'closeSession.verifyDrawer')
          )}
        </p>
        <button
          type="button"
          className="min-h-11 px-4 rounded-lg bg-pos-text text-pos-bg"
          onClick={() => {
            setChecking(true);
            setAttempt((n) => n + 1);
          }}
        >
          {t('offlineQueue.retry')}
        </button>
        <button type="button" className="min-h-11 px-4" onClick={() => navigate('/offline')}>
          {t('offlineQueue.title')}
        </button>
        <button type="button" className="min-h-11 px-4" onClick={endSession}>
          {t('openSession.switchEmployee')}
        </button>
      </div>
    </>
  );
};

export default RegisterSessionGate;
