import React, { useEffect, useRef, useState } from 'react';
import { useTranslation } from 'react-i18next';
import { BellOff, BellRing } from 'lucide-react';
import { toast } from 'sonner';
import {
  useNotificationPreferences,
  usePauseNotifications,
} from '../hooks/queries/useNotificationPreferences';
import { TimeMenu } from './TimeMenu';
import { usePauseOptions, useReaderZone } from './timeOptions';
import { shortWhen } from './when';

/** Whether email and push are paused right now, and until when. */
export function usePaused(): Date | null {
  const { data } = useNotificationPreferences();
  const until = data?.pausedUntil ?? null;
  const [, tick] = useState(0);
  // Re-render when the pause ends, so the control resets on its own.
  useEffect(() => {
    if (!until) return;
    const wait = until.getTime() - Date.now();
    if (wait <= 0) return;
    const id = window.setTimeout(() => tick((n) => n + 1), Math.min(wait + 500, 2 ** 31 - 1));
    return () => window.clearTimeout(id);
  }, [until]);
  return until && until.getTime() > Date.now() ? until : null;
}

/**
 * Pause notifications: email and push wait, the bell keeps filling. Shows
 * "Paused until …" with Resume while a pause runs.
 */
export const PauseControl: React.FC<{ compact?: boolean }> = ({ compact = false }) => {
  const { t, i18n } = useTranslation();
  const zone = useReaderZone();
  const options = usePauseOptions(zone);
  const pause = usePauseNotifications();
  const paused = usePaused();
  const anchor = useRef<HTMLButtonElement>(null);
  const [open, setOpen] = useState(false);

  const set = (until: Date | null) =>
    pause.mutate(until, {
      onSuccess: () =>
        toast.success(
          until
            ? t('notifications.pause.pausedToast', { time: shortWhen(until, zone, i18n.language) })
            : t('notifications.pause.resumedToast')
        ),
      onError: () => toast.error(t('notifications.actionFailed')),
    });

  if (paused) {
    const label = t('notifications.pause.pausedUntil', {
      time: shortWhen(paused, zone, i18n.language),
    });
    return (
      <div
        className={`notif-paused${compact ? ' is-compact' : ''}`}
        role="status"
        title={compact ? label : undefined}
      >
        <BellOff size={15} aria-hidden="true" />
        {/* In the bell's narrow header the time is in the tooltip. */}
        <span className={compact ? 'sr-only' : undefined}>{label}</span>
        <button type="button" onClick={() => set(null)} disabled={pause.isPending}>
          {t('notifications.pause.resume')}
        </button>
      </div>
    );
  }

  return (
    <>
      <button
        ref={anchor}
        type="button"
        className={`notif-pause-button${compact ? ' is-compact' : ''}`}
        aria-haspopup="dialog"
        aria-expanded={open}
        title={t('notifications.pause.hint')}
        onClick={() => setOpen((v) => !v)}
      >
        <BellRing size={15} aria-hidden="true" />
        <span className={compact ? 'sr-only' : undefined}>{t('notifications.pause.button')}</span>
      </button>
      <TimeMenu
        open={open}
        anchorRef={anchor}
        onClose={() => setOpen(false)}
        title={t('notifications.pause.title')}
        options={open ? options() : []}
        zone={zone}
        confirmLabel={t('notifications.pause.confirm')}
        onPick={(at) => set(at)}
      />
    </>
  );
};
