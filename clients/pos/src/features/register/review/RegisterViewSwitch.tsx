import React, { useRef } from 'react';
import { useTranslation } from 'react-i18next';

export type RegisterView = 'record' | 'review';

const VIEWS: readonly RegisterView[] = ['record', 'review'];

export const registerTabId = (view: RegisterView): string => `register-view-tab-${view}`;
export const registerPanelId = (view: RegisterView): string => `register-view-panel-${view}`;

interface RegisterViewSwitchProps {
  value: RegisterView;
  /** How many entries wait for this manager. */
  waiting: number;
  onChange: (view: RegisterView) => void;
}

/** Record or To review: a tablist with arrow, Home and End keys. */
const RegisterViewSwitch: React.FC<RegisterViewSwitchProps> = ({ value, waiting, onChange }) => {
  const { t, i18n } = useTranslation();
  const labels: Record<RegisterView, string> = {
    record: t('register.review.tabs.record'),
    review: t('register.review.tabs.review'),
  };
  const tabs = useRef<Partial<Record<RegisterView, HTMLButtonElement | null>>>({});

  const select = (view: RegisterView) => {
    onChange(view);
    tabs.current[view]?.focus();
  };

  const handleKeyDown = (event: React.KeyboardEvent<HTMLDivElement>) => {
    const index = VIEWS.indexOf(value);
    // Arrow keys follow the reading direction: in Arabic the next tab is on the left.
    const rtl = i18n.dir() === 'rtl';
    let next: number | null = null;
    if (event.key === (rtl ? 'ArrowLeft' : 'ArrowRight')) next = (index + 1) % VIEWS.length;
    else if (event.key === (rtl ? 'ArrowRight' : 'ArrowLeft'))
      next = (index - 1 + VIEWS.length) % VIEWS.length;
    else if (event.key === 'Home') next = 0;
    else if (event.key === 'End') next = VIEWS.length - 1;
    if (next === null) return;
    event.preventDefault();
    select(VIEWS[next]);
  };

  return (
    <div
      role="tablist"
      aria-label={t('register.title')}
      onKeyDown={handleKeyDown}
      className="inline-flex max-w-full items-center gap-1 rounded-xl border border-pos-border bg-white/8 p-1"
    >
      {VIEWS.map((view) => {
        const selected = view === value;
        return (
          <button
            key={view}
            ref={(node) => {
              tabs.current[view] = node;
            }}
            id={registerTabId(view)}
            type="button"
            role="tab"
            aria-selected={selected}
            aria-controls={selected ? registerPanelId(view) : undefined}
            tabIndex={selected ? 0 : -1}
            onClick={() => select(view)}
            className={`inline-flex h-11 min-w-28 items-center justify-center gap-2 rounded-lg px-4 text-sm font-semibold transition-colors focus-visible:outline-2 focus-visible:outline-offset-2 focus-visible:outline-emerald-400 ${
              selected ? 'bg-pos-text text-pos-bg shadow-sm' : 'text-pos-muted hover:text-pos-text'
            }`}
          >
            <span>{labels[view]}</span>
            {view === 'review' && waiting > 0 && (
              <span
                className={`inline-flex h-6 min-w-6 items-center justify-center rounded-full px-1.5 text-xs font-bold tabular-nums ${
                  selected ? 'bg-pos-bg/15 text-pos-bg' : 'bg-white/10 text-pos-text'
                }`}
              >
                {waiting}
              </span>
            )}
          </button>
        );
      })}
    </div>
  );
};

export default RegisterViewSwitch;
