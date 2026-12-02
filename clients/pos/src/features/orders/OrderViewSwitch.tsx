import React, { useRef } from 'react';
import type { OrderView } from './orderViews';

const VIEWS: readonly { id: OrderView; label: string }[] = [
  { id: 'active', label: 'Active' },
  { id: 'past', label: 'Past' },
];

export function orderViewTabId(view: OrderView): string {
  return `orders-view-tab-${view}`;
}

interface OrderViewSwitchProps {
  value: OrderView;
  /** null while a count is unknown (loading, or not countable in this scope). */
  counts: Record<OrderView, number | null>;
  onChange: (view: OrderView) => void;
  panelId: string;
}

/** Active / Past segmented control: a tablist with arrow, Home and End keys. */
const OrderViewSwitch: React.FC<OrderViewSwitchProps> = ({ value, counts, onChange, panelId }) => {
  const tabs = useRef<Partial<Record<OrderView, HTMLButtonElement | null>>>({});

  const select = (view: OrderView) => {
    onChange(view);
    tabs.current[view]?.focus();
  };

  const handleKeyDown = (event: React.KeyboardEvent<HTMLDivElement>) => {
    const index = VIEWS.findIndex((view) => view.id === value);
    let next: number | null = null;
    if (event.key === 'ArrowRight' || event.key === 'ArrowDown') next = (index + 1) % VIEWS.length;
    else if (event.key === 'ArrowLeft' || event.key === 'ArrowUp')
      next = (index - 1 + VIEWS.length) % VIEWS.length;
    else if (event.key === 'Home') next = 0;
    else if (event.key === 'End') next = VIEWS.length - 1;
    if (next === null) return;
    event.preventDefault();
    select(VIEWS[next].id);
  };

  return (
    <div
      role="tablist"
      aria-label="Orders"
      onKeyDown={handleKeyDown}
      className="inline-flex items-center gap-1 p-1 rounded-xl bg-white/8 border border-pos-border"
    >
      {VIEWS.map((view) => {
        const selected = view.id === value;
        const count = counts[view.id];
        return (
          <button
            key={view.id}
            ref={(node) => {
              tabs.current[view.id] = node;
            }}
            id={orderViewTabId(view.id)}
            type="button"
            role="tab"
            aria-selected={selected}
            aria-controls={panelId}
            tabIndex={selected ? 0 : -1}
            onClick={() => select(view.id)}
            className={`h-10 min-w-28 px-4 rounded-lg inline-flex items-center justify-center gap-2 text-sm font-semibold transition-colors focus-visible:outline-2 focus-visible:outline-offset-2 focus-visible:outline-emerald-400 ${
              selected ? 'bg-pos-text text-pos-bg shadow-sm' : 'text-pos-muted hover:text-pos-text'
            }`}
          >
            <span>{view.label}</span>
            {count !== null && (
              <span
                className={`min-w-6 h-6 px-1.5 rounded-full inline-flex items-center justify-center text-xs font-bold tabular-nums ${
                  selected ? 'bg-pos-bg/15 text-pos-bg' : 'bg-white/10 text-pos-text'
                }`}
              >
                {count}
              </span>
            )}
          </button>
        );
      })}
    </div>
  );
};

export default OrderViewSwitch;
