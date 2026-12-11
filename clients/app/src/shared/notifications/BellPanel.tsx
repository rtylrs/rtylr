import React, { useEffect, useLayoutEffect, useRef, useState } from 'react';
import { createPortal } from 'react-dom';
import { Link } from '@tanstack/react-router';
import { useTranslation } from 'react-i18next';
import { CheckCheck, X } from 'lucide-react';
import { useThemeScope } from '@voxire/ui';
import { useMarkAllNotificationsRead } from '../hooks/queries/useNotifications';
import { NotificationList } from './NotificationList';
import { PauseControl } from './PauseControl';
import './notifications.css';

export type BellPanelProps = {
  open: boolean;
  onClose: () => void;
  anchorRef: React.RefObject<HTMLElement | null>;
  /** Phone: a full-screen sheet instead of a panel under the bell. */
  fullScreen: boolean;
  unreadCount: number;
};

const PANEL_WIDTH = 420;
const PANEL_ROWS = 5;

/** The bell's quick view: what needs the reader, then the latest updates. */
export const BellPanel: React.FC<BellPanelProps> = ({
  open,
  onClose,
  anchorRef,
  fullScreen,
  unreadCount,
}) => {
  const { t, i18n } = useTranslation();
  const scope = useThemeScope();
  const panelRef = useRef<HTMLDivElement>(null);
  const markAll = useMarkAllNotificationsRead();
  const [position, setPosition] = useState<{ top: number; left: number } | null>(null);

  useLayoutEffect(() => {
    if (!open || fullScreen || !anchorRef.current) return;
    const place = () => {
      const rect = anchorRef.current?.getBoundingClientRect();
      if (!rect) return;
      const rtl = i18n.dir?.() === 'rtl';
      const width = Math.min(PANEL_WIDTH, window.innerWidth - 16);
      const left = rtl
        ? Math.max(8, Math.min(rect.left, window.innerWidth - width - 8))
        : Math.max(8, Math.min(rect.right - width, window.innerWidth - width - 8));
      setPosition({ top: rect.bottom + 8, left });
    };
    place();
    window.addEventListener('resize', place);
    return () => window.removeEventListener('resize', place);
  }, [open, fullScreen, anchorRef, i18n]);

  useEffect(() => {
    if (!open) return;
    const anchor = anchorRef.current;
    panelRef.current?.focus();
    const onKey = (event: KeyboardEvent) => {
      if (event.key === 'Escape') onClose();
    };
    const onPointer = (event: PointerEvent) => {
      const target = event.target as Node;
      if (panelRef.current?.contains(target) || anchor?.contains(target)) return;
      // A snooze or pause menu opened from the panel floats outside it.
      if (target instanceof Element && target.closest('.notif-time-menu')) return;
      onClose();
    };
    document.addEventListener('keydown', onKey);
    document.addEventListener('pointerdown', onPointer);
    return () => {
      document.removeEventListener('keydown', onKey);
      document.removeEventListener('pointerdown', onPointer);
      anchor?.focus();
    };
  }, [open, onClose, anchorRef]);

  if (!open) return null;

  const title = t('common.nav.notifications');
  const markAllButton = (
    <button
      type="button"
      className="portal-text-button inline-flex items-center gap-1.5 text-[13.5px] px-2 py-1.5 rounded-md hover:bg-[var(--dash-hover)]"
      style={{ color: 'var(--dash-text-dim)' }}
      onClick={() => markAll.mutate()}
      disabled={unreadCount === 0 || markAll.isPending}
    >
      <CheckCheck size={15} aria-hidden="true" />
      {t('notifications.markAllRead')}
    </button>
  );

  const panel = fullScreen ? (
    <div
      ref={panelRef}
      role="dialog"
      aria-modal="true"
      aria-label={title}
      tabIndex={-1}
      className="fixed inset-0 z-[60] flex flex-col outline-none"
      style={{ background: 'var(--dash-card)', ...scope }}
      data-theme-scope={scope ? '' : undefined}
    >
      <div className="flex items-center justify-between gap-2 px-5 pt-4 pb-2">
        <h2 className="text-2xl font-bold m-0">{title}</h2>
        <span className="flex-1" />
        <PauseControl compact />
        <button
          type="button"
          className="portal-icon-button rounded-full"
          style={{ background: 'var(--dash-hover)' }}
          onClick={onClose}
          aria-label={t('notifications.close')}
        >
          <X size={18} />
        </button>
      </div>
      <div className="flex-1 overflow-y-auto pb-24">
        <NotificationList touch onOpened={onClose} />
      </div>
      <div
        className="absolute inset-x-0 bottom-0 px-5 pt-3 pb-6"
        style={{ background: 'linear-gradient(to top, var(--dash-card) 70%, transparent)' }}
      >
        <button
          type="button"
          className="w-full h-[50px] rounded-[14px] font-semibold text-[15px]"
          style={{
            border: '1px solid var(--dash-border)',
            background: 'var(--dash-card)',
            color: 'var(--dash-text)',
          }}
          onClick={() => markAll.mutate()}
          disabled={unreadCount === 0 || markAll.isPending}
        >
          {t('notifications.markAllRead')}
        </button>
      </div>
    </div>
  ) : (
    <div
      ref={panelRef}
      role="dialog"
      aria-label={title}
      tabIndex={-1}
      className="fixed z-[60] flex flex-col rounded-[14px] overflow-hidden outline-none"
      style={{
        top: position?.top ?? 56,
        left: position?.left ?? 8,
        width: `min(${PANEL_WIDTH}px, calc(100vw - 16px))`,
        maxHeight: 'min(640px, calc(100vh - 80px))',
        background: 'var(--dash-card)',
        border: '1px solid var(--dash-border)',
        boxShadow: '0 16px 40px rgba(0,0,0,0.18)',
        ...scope,
      }}
      data-theme-scope={scope ? '' : undefined}
    >
      <div className="flex items-center justify-between gap-2 ps-[18px] pe-3 pt-3.5 pb-1">
        <h2 className="text-[17px] font-bold m-0">{title}</h2>
        <div className="flex items-center gap-1">
          <PauseControl compact />
          {markAllButton}
        </div>
      </div>
      <div className="flex-1 overflow-y-auto">
        <NotificationList limit={PANEL_ROWS} onOpened={onClose} />
      </div>
      <div className="text-center py-3" style={{ borderTop: '1px solid var(--dash-border)' }}>
        <Link
          to="/notifications"
          className="font-semibold text-sm"
          style={{ color: 'var(--dash-text)' }}
          onClick={onClose}
        >
          {t('notifications.seeAll')}
        </Link>
      </div>
    </div>
  );

  return createPortal(panel, document.body);
};
