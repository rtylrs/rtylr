import { createOneKitClient } from '@voxire/api';
import { SessionServiceClient } from '@voxire/voxie/pos/session/v1/client';
import React, { useEffect, useRef, useState } from 'react';
import { useTranslation } from 'react-i18next';
import { toast } from 'sonner';
import { useEmployeeSessionStore } from '../../shared/stores/employeeSessionStore';
import { formatCurrency } from '../../shared/utils/format';
import { ALREADY_OPEN_TOAST, openRegisterErrorKey, openRegisterSession } from './openSessionWorkflow';
import { drawerOpenedText } from './useDrawerOpened';

const sessionClient = createOneKitClient(SessionServiceClient, 'pos');

/** Long enough to read before counting cash that belongs to another drawer. */
const ALREADY_OPEN_TOAST_MS = 30_000;

const OpenRegisterScreen: React.FC = () => {
  const { t, i18n } = useTranslation();
  const endSession = useEmployeeSessionStore((s) => s.endSession);
  const [openingFloat, setOpeningFloat] = useState('');
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState<string | null>(null);
  // Two submits inside one tick would race to open two sessions.
  const openingRef = useRef(false);
  const mounted = useRef(true);
  useEffect(() => {
    mounted.current = true;
    return () => { mounted.current = false; };
  }, []);

  const open = async (event: React.FormEvent) => {
    event.preventDefault();
    if (openingRef.current) return;
    openingRef.current = true;
    setBusy(true);
    setError(null);
    try {
      const result = await openRegisterSession({
        floatInput: openingFloat,
        openSession: (payload) => sessionClient.openSession(payload),
        mounted: () => mounted.current,
      });
      if (result.status === 'opened') {
        toast.success(
          t('openSession.openedToast', { amount: formatCurrency(result.openingFloat) })
        );
      } else if (result.refused) {
        const date = drawerOpenedText(result.openedAt, i18n.language);
        toast.warning(
          date ? t('openSession.alreadyOpenSince', { date }) : t('openSession.alreadyOpenCheck'),
          { id: ALREADY_OPEN_TOAST, duration: ALREADY_OPEN_TOAST_MS }
        );
      } else {
        toast.success(t('openSession.alreadyOpenToast'));
      }
    } catch (err) {
      if (!mounted.current) return;
      setError(t(openRegisterErrorKey(err)));
      openingRef.current = false;
      setBusy(false);
    }
  };

  return (
    <div className="min-h-screen flex items-center justify-center bg-pos-bg p-6">
      <form
        onSubmit={(event) => void open(event)}
        className="w-full max-w-sm bg-pos-card border border-pos-border rounded-2xl p-8 flex flex-col gap-5"
      >
        <div className="flex flex-col gap-1 text-center">
          <h1 className="text-lg font-bold text-pos-text">{t('openSession.title')}</h1>
          <p className="text-xs text-pos-muted">
            {t('openSession.description')}
          </p>
        </div>
        <div>
          <label htmlFor="opening-float" className="text-xs text-pos-muted">
            {t('openSession.openingFloat')}
          </label>
          <input
            id="opening-float"
            type="number"
            inputMode="decimal"
            min="0"
            step="any"
            autoFocus
            value={openingFloat}
            onChange={(e) => setOpeningFloat(e.target.value)}
            placeholder="0.00"
            disabled={busy}
            className="w-full h-14 mt-1 px-4 rounded-lg bg-white/8 border border-pos-border text-pos-text text-xl outline-none focus:border-white/25"
          />
        </div>
        {error && (
          <p role="alert" className="text-xs text-destructive text-center">
            {error}
          </p>
        )}
        <button
          type="submit"
          disabled={busy}
          className="w-full h-14 rounded-xl bg-pos-text text-pos-bg font-bold disabled:opacity-50"
        >
          {busy ? t('openSession.opening') : t('openSession.submit')}
        </button>
        <button
          type="button"
          onClick={endSession}
          disabled={busy}
          className="text-xs text-pos-muted hover:text-pos-text underline disabled:opacity-40"
        >
          {t('openSession.switchEmployee')}
        </button>
      </form>
    </div>
  );
};

export default OpenRegisterScreen;
