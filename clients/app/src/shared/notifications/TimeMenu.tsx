import React, { useEffect, useLayoutEffect, useRef, useState } from 'react';
import { createPortal } from 'react-dom';
import { useTranslation } from 'react-i18next';
import { useThemeScope } from '@voxire/ui';
import { fromLocalInput, MAX_AHEAD_MS, toLocalInput, withinWindow } from './when';

export type TimeOption = { key: string; label: string; hint: string; at: Date };

export type TimeMenuProps = {
  open: boolean;
  /** The control it opens from; focus returns there on close. */
  anchorRef: React.RefObject<HTMLElement | null>;
  onClose: () => void;
  /** Heading, for example "Snooze until". */
  title: string;
  options: TimeOption[];
  /** The time zone custom times are read in. */
  zone: string;
  /** The button that saves a custom time, for example "Snooze". */
  confirmLabel: string;
  onPick: (at: Date) => void;
};

const WIDTH = 260;

/**
 * A short list of times plus "Pick a time", floating under its control. It
 * sits on top of the page, so rows near the bottom of a list never clip it.
 */
export const TimeMenu: React.FC<TimeMenuProps> = ({
  open,
  anchorRef,
  onClose,
  title,
  options,
  zone,
  confirmLabel,
  onPick,
}) => {
  const { t, i18n } = useTranslation();
  const scope = useThemeScope();
  const ref = useRef<HTMLDivElement>(null);
  const [position, setPosition] = useState<{ top: number; left: number } | null>(null);
  const [custom, setCustom] = useState(false);
  const [value, setValue] = useState('');
  const [error, setError] = useState(false);

  useLayoutEffect(() => {
    if (!open) return;
    setCustom(false);
    setError(false);
    setValue(toLocalInput(new Date(Date.now() + 2 * 3_600_000), zone));
    const place = () => {
      const rect = anchorRef.current?.getBoundingClientRect();
      if (!rect) return;
      const rtl = i18n.dir?.() === 'rtl';
      const width = Math.min(WIDTH, window.innerWidth - 16);
      const left = rtl
        ? Math.max(8, Math.min(rect.left, window.innerWidth - width - 8))
        : Math.max(8, Math.min(rect.right - width, window.innerWidth - width - 8));
      const height = ref.current?.offsetHeight ?? 280;
      const below = rect.bottom + 6;
      const top =
        below + height > window.innerHeight - 8 ? Math.max(8, rect.top - height - 6) : below;
      setPosition({ top, left });
    };
    place();
    window.addEventListener('resize', place);
    window.addEventListener('scroll', place, true);
    return () => {
      window.removeEventListener('resize', place);
      window.removeEventListener('scroll', place, true);
    };
  }, [open, anchorRef, i18n, zone]);

  useEffect(() => {
    if (!open) return;
    const anchor = anchorRef.current;
    ref.current?.querySelector<HTMLElement>('button')?.focus();
    const onKey = (event: KeyboardEvent) => {
      if (event.key === 'Escape') {
        event.stopPropagation();
        onClose();
        return;
      }
      if (event.key !== 'ArrowDown' && event.key !== 'ArrowUp') return;
      const items = Array.from(
        ref.current?.querySelectorAll<HTMLElement>('[data-time-option]') ?? []
      );
      const at = items.indexOf(document.activeElement as HTMLElement);
      if (at === -1 || items.length === 0) return;
      event.preventDefault();
      const next = (at + (event.key === 'ArrowDown' ? 1 : -1) + items.length) % items.length;
      items[next].focus();
    };
    const onPointer = (event: PointerEvent) => {
      const target = event.target as Node;
      if (ref.current?.contains(target) || anchor?.contains(target)) return;
      onClose();
    };
    document.addEventListener('keydown', onKey, true);
    document.addEventListener('pointerdown', onPointer);
    return () => {
      document.removeEventListener('keydown', onKey, true);
      document.removeEventListener('pointerdown', onPointer);
      if (anchor && document.activeElement && ref.current?.contains(document.activeElement))
        anchor.focus();
    };
  }, [open, anchorRef, onClose]);

  if (!open) return null;

  const pick = (at: Date) => {
    onPick(at);
    onClose();
  };

  const save = () => {
    const at = fromLocalInput(value, zone);
    if (!withinWindow(at)) {
      setError(true);
      return;
    }
    pick(at);
  };

  const now = new Date();

  return createPortal(
    <div
      ref={ref}
      role="dialog"
      aria-label={title}
      className="notif-ui notif-time-menu"
      style={{
        top: position?.top ?? -9999,
        left: position?.left ?? -9999,
        width: `min(${WIDTH}px, calc(100vw - 16px))`,
        ...scope,
      }}
      data-theme-scope={scope ? '' : undefined}
      onClick={(event) => event.stopPropagation()}
    >
      <div className="notif-time-title">{title}</div>
      {options.map((option) => (
        <button
          key={option.key}
          type="button"
          data-time-option=""
          className="notif-time-option"
          onClick={() => pick(option.at)}
        >
          <span>{option.label}</span>
          <span className="notif-time-hint">{option.hint}</span>
        </button>
      ))}
      {!custom ? (
        <button
          type="button"
          data-time-option=""
          className="notif-time-option"
          onClick={() => setCustom(true)}
        >
          <span>{t('notifications.time.pick')}</span>
        </button>
      ) : (
        <form
          className="notif-time-custom"
          onSubmit={(event) => {
            event.preventDefault();
            save();
          }}
        >
          <label className="sr-only" htmlFor="notif-time-input">
            {t('notifications.time.pick')}
          </label>
          <input
            id="notif-time-input"
            type="datetime-local"
            className="notif-time"
            value={value}
            min={toLocalInput(now, zone)}
            max={toLocalInput(new Date(now.getTime() + MAX_AHEAD_MS), zone)}
            aria-invalid={error || undefined}
            aria-describedby="notif-time-help"
            autoFocus
            onChange={(event) => {
              setValue(event.target.value);
              setError(false);
            }}
          />
          <p id="notif-time-help" className={error ? 'notif-time-error' : 'notif-time-hint'}>
            {error ? t('notifications.time.invalid') : t('notifications.time.zone', { zone })}
          </p>
          <button type="submit" className="notif-time-save">
            {confirmLabel}
          </button>
        </form>
      )}
    </div>,
    document.body
  );
};
