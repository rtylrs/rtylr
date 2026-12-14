import { useEffect, useRef, useState } from 'react';
import { useTranslation } from 'react-i18next';
import { EFFORT_PRESETS, formatEffortMinutes, parseEffortInput } from '../lib/effortPresets';
import { withAlpha } from '../lib/colorUtils';

interface EffortPickerProps {
  /** Effort in minutes; undefined or 0 means none. */
  value: number | undefined;
  /** May return the save's promise; if it rejects, the Custom box shows the saved value again. */
  onChange: (minutes: number | undefined) => void | Promise<unknown>;
  disabled?: boolean;
  /** Tooltip shown on every chip when disabled. */
  disabledTitle?: string;
}

const isPreset = (m: number | undefined) =>
  m != null && (EFFORT_PRESETS as readonly number[]).includes(m);

/**
 * Effort chips (None, 15m to 1d) plus a Custom box for any other value,
 * shared by the task side panel and the New task form.
 */
export default function EffortPicker({
  value,
  onChange,
  disabled,
  disabledTitle,
}: EffortPickerProps) {
  const { t } = useTranslation();
  const hasValue = value != null && value > 0;
  const customValue = hasValue && !isPreset(value) ? formatEffortMinutes(value) : '';
  const [draft, setDraft] = useState(customValue);
  const [invalid, setInvalid] = useState(false);

  useEffect(() => {
    setDraft(customValue);
    setInvalid(false);
  }, [customValue]);

  // Saves run one after another, so the server keeps the last pick: leaving the
  // Custom box for a chip commits the typed value on blur and then the chip,
  // and two requests in flight together could land in either order.
  const pendingRef = useRef<Promise<void> | null>(null);
  // Failures are reported by the caller (the update hook toasts); catching here
  // only keeps a rejected save from surfacing as an unhandled rejection.
  const save = (minutes: number | undefined, onFail?: () => void) => {
    const start = (): Promise<unknown> => {
      try {
        return Promise.resolve(onChange(minutes));
      } catch (error) {
        return Promise.reject(error);
      }
    };
    const run = pendingRef.current ? pendingRef.current.then(start) : start();
    const settled = run.then(
      () => undefined,
      () => onFail?.()
    );
    pendingRef.current = settled;
    void settled.then(() => {
      if (pendingRef.current === settled) pendingRef.current = null;
    });
  };

  const commitDraft = () => {
    const text = draft.trim();
    if (text === '' || text === customValue) {
      setInvalid(false);
      return;
    }
    const minutes = parseEffortInput(text);
    if (minutes == null) {
      setInvalid(true);
      return;
    }
    setInvalid(false);
    // The value prop does not change when a save fails, so the reset effect
    // never runs; put the saved value back here instead.
    save(minutes, () => setDraft(customValue));
  };

  const chipStyle = (selected: boolean) => ({
    background: selected ? 'var(--accent-muted)' : 'transparent',
    color: 'var(--flow-text)',
    border: selected
      ? `1px solid ${withAlpha('var(--accent)', 40)}`
      : '1px solid var(--flow-border)',
  });

  return (
    <div className="flex flex-col gap-1">
      <div className="flex flex-wrap items-center gap-1">
        <button
          type="button"
          onClick={() => save(undefined)}
          disabled={disabled}
          title={disabled ? disabledTitle : undefined}
          aria-pressed={!hasValue}
          className="text-flow-meta px-2 py-1 rounded-md disabled:opacity-40"
          style={{
            background: !hasValue ? 'var(--flow-hover)' : 'transparent',
            color: 'var(--flow-text-muted)',
            border: '1px solid var(--flow-border)',
          }}
        >
          {t('flow.quickCreate.noEffort')}
        </button>
        {EFFORT_PRESETS.map((m) => (
          <button
            key={m}
            type="button"
            onClick={() => save(m)}
            disabled={disabled}
            aria-pressed={value === m}
            title={disabled ? disabledTitle : t('flow.effort.presetTitle', { count: m })}
            className="text-flow-meta px-2 py-1 rounded-md transition-colors disabled:opacity-40"
            style={chipStyle(value === m)}
          >
            {formatEffortMinutes(m)}
          </button>
        ))}
        <input
          type="text"
          inputMode="decimal"
          value={draft}
          disabled={disabled}
          onChange={(e) => {
            setDraft(e.target.value);
            setInvalid(false);
          }}
          onBlur={commitDraft}
          onKeyDown={(e) => {
            if (e.key === 'Enter') {
              e.preventDefault();
              e.stopPropagation();
              commitDraft();
            }
            if (e.key === 'Escape' && draft !== customValue) {
              e.stopPropagation();
              setDraft(customValue);
              setInvalid(false);
            }
          }}
          placeholder={t('flow.effort.customPlaceholder')}
          aria-label={t('flow.effort.customLabel')}
          aria-invalid={invalid || undefined}
          className="w-36 sm:w-28 px-2 py-1 flow-focus rounded-md text-base sm:text-flow-meta bg-transparent disabled:opacity-40"
          style={{
            ...chipStyle(customValue !== '' && draft === customValue),
            borderColor: invalid ? 'var(--flow-danger-fg)' : undefined,
          }}
        />
      </div>
      {invalid && (
        <p role="alert" className="text-flow-meta" style={{ color: 'var(--flow-danger-fg)' }}>
          {t('flow.effort.invalid')}
        </p>
      )}
    </div>
  );
}
