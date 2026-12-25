import React, { useRef } from 'react';
import { Check, ChevronDown } from 'lucide-react';
import {
  DropdownMenu,
  DropdownMenuContent,
  DropdownMenuItem,
  DropdownMenuSeparator,
  DropdownMenuTrigger,
} from '@voxire/ui';

export interface FlowSelectOption {
  value: string;
  label: string;
  /** A code read before the label, such as a task ID. Always left to right. */
  prefix?: string;
  /** Rendered before the label, in the trigger and in the list. */
  icon?: React.ReactNode;
}

/** An option as one line of text: for the trigger, its name and typing to find it. */
const optionText = (option: Pick<FlowSelectOption, 'label' | 'prefix'>): string =>
  option.prefix ? `${option.prefix} ${option.label}` : option.label;

/**
 * The words of an option in the open list. The label takes the direction of
 * its own first letter, so a long one is cut at its end; a prefix stays apart
 * from it, or a Latin task ID would decide the direction of an Arabic title.
 */
function OptionLabel({ label, prefix }: Pick<FlowSelectOption, 'label' | 'prefix'>) {
  return (
    <>
      {prefix && (
        <span dir="ltr" className="shrink-0">
          {prefix}
        </span>
      )}
      <span dir="auto" className="min-w-0 flex-1 truncate text-left [[dir='rtl']_&]:text-right">
        {label}
      </span>
    </>
  );
}

interface FlowSelectProps {
  value: string;
  options: FlowSelectOption[];
  onChange: (value: string) => void;
  /** Accessible name of the control. The current value is appended for assistive tech. */
  label: string;
  disabled?: boolean;
  /** Shown when no option matches `value`. */
  placeholder?: string;
  /** Rendered before the trigger text, e.g. an avatar. Overrides the option icon. */
  leading?: React.ReactNode;
  /** Muted text colour for secondary controls. */
  muted?: boolean;
  className?: string;
  /** A command after the options, such as creating a new one. */
  action?: { label: string; icon?: React.ReactNode; onSelect: () => void };
}

/** The open list of every Flow dropdown: card colour, border and shadow. */
export const FLOW_MENU_SURFACE: React.CSSProperties = {
  background: 'var(--flow-card)',
  border: '1px solid var(--flow-border)',
  boxShadow: 'var(--flow-shadow)',
};

/**
 * One option in a Flow dropdown: an optional icon, the label, and a check when
 * it is the chosen one. With `checkable` it is one of several that can be on
 * at once (a menuitemcheckbox), and choosing it keeps the menu open.
 */
export function FlowMenuItem({
  label,
  prefix,
  icon,
  selected,
  checkable = false,
  onSelect,
}: {
  label: string;
  prefix?: string;
  icon?: React.ReactNode;
  selected: boolean;
  checkable?: boolean;
  onSelect: () => void;
}): React.JSX.Element {
  return (
    <DropdownMenuItem
      // Spread only when set: an explicit undefined would wipe Radix's own role.
      {...(checkable
        ? { role: 'menuitemcheckbox', 'aria-checked': selected }
        : { 'aria-current': selected ? ('true' as const) : undefined })}
      onSelect={(event) => {
        if (checkable) event.preventDefault();
        onSelect();
      }}
      // Two spans would otherwise run together as one word for a screen reader.
      aria-label={prefix ? optionText({ label, prefix }) : undefined}
      textValue={optionText({ label, prefix })}
      className="text-flow-meta"
      style={{ color: 'var(--flow-text)' }}
    >
      {icon}
      <OptionLabel label={label} prefix={prefix} />
      {selected && <Check size={13} aria-hidden="true" className="shrink-0" />}
    </DropdownMenuItem>
  );
}

/**
 * A styled replacement for the native `<select>` in Flow's properties rail.
 *
 * The OS draws a native select's open list, so it ignores the theme and cannot
 * be restyled. This keeps the same contract (a value, a list of options, one
 * change callback) on top of the shared DropdownMenu, which supplies keyboard
 * navigation, focus return, collision handling and the theme scope.
 */
export const FlowSelect: React.FC<FlowSelectProps> = ({
  value,
  options,
  onChange,
  label,
  disabled = false,
  placeholder,
  leading,
  muted = false,
  className,
  action,
}) => {
  const selected = options.find((option) => option.value === value);
  // The action runs once the menu has closed and given focus back, so a
  // dialog it opens does not fight the menu's focus trap.
  const actionChosen = useRef(false);
  const text = selected ? optionText(selected) : (placeholder ?? '');

  return (
    <DropdownMenu>
      <DropdownMenuTrigger
        disabled={disabled}
        aria-label={text && text !== label ? `${label}: ${text}` : label}
        className={`flow-select-trigger group flex w-full min-w-0 items-center gap-2 rounded-md px-2.5 py-1.5 text-start text-flow-meta transition-colors hover:bg-[var(--flow-hover)] disabled:cursor-default disabled:opacity-70 disabled:hover:bg-[var(--flow-input-bg)] ${className ?? ''}`}
        style={{
          color: muted || !selected ? 'var(--flow-text-muted)' : 'var(--flow-text)',
          background: 'var(--flow-input-bg)',
          border: '1px solid var(--flow-border-control)',
        }}
      >
        {leading ?? selected?.icon}
        {selected?.prefix ? (
          <OptionLabel label={selected.label} prefix={selected.prefix} />
        ) : (
          <span className="min-w-0 flex-1 truncate">{text}</span>
        )}
        <ChevronDown
          size={13}
          aria-hidden="true"
          className="shrink-0 opacity-60 transition-transform group-data-[state=open]:rotate-180"
        />
      </DropdownMenuTrigger>
      <DropdownMenuContent
        onCloseAutoFocus={(event) => {
          if (!actionChosen.current || !action) return;
          actionChosen.current = false;
          event.preventDefault();
          action.onSelect();
        }}
        align="start"
        className="max-h-[260px] min-w-[var(--radix-dropdown-menu-trigger-width)] overflow-y-auto"
        style={FLOW_MENU_SURFACE}
      >
        {options.map((option) => {
          const isSelected = option.value === value;
          return (
            <FlowMenuItem
              key={option.value}
              label={option.label}
              prefix={option.prefix}
              icon={option.icon}
              selected={isSelected}
              onSelect={() => {
                if (!isSelected) onChange(option.value);
              }}
            />
          );
        })}
        {action && (
          <>
            <DropdownMenuSeparator />
            <DropdownMenuItem
              onSelect={() => {
                actionChosen.current = true;
              }}
              className="text-flow-meta"
              style={{ color: 'var(--flow-text-muted)' }}
            >
              {action.icon}
              <span className="min-w-0 flex-1 truncate">{action.label}</span>
            </DropdownMenuItem>
          </>
        )}
      </DropdownMenuContent>
    </DropdownMenu>
  );
};

interface FlowMultiSelectProps {
  values: readonly string[];
  options: FlowSelectOption[];
  onChange: (values: string[]) => void;
  label: string;
  disabled?: boolean;
  /** Shown when nothing is picked. */
  placeholder?: string;
  className?: string;
}

/**
 * FlowSelect for several values: the same trigger and menu, with a check per
 * picked option. Picking keeps the menu open so several can be toggled in one
 * go; the trigger lists what is picked, in option order.
 */
export const FlowMultiSelect: React.FC<FlowMultiSelectProps> = ({
  values,
  options,
  onChange,
  label,
  disabled = false,
  placeholder,
  className,
}) => {
  const picked = options.filter((option) => values.includes(option.value));
  const text = picked.length > 0 ? picked.map(optionText).join(', ') : placeholder;

  return (
    <DropdownMenu>
      <DropdownMenuTrigger
        disabled={disabled}
        aria-label={text && text !== label ? `${label}: ${text}` : label}
        className={`flow-select-trigger group flex w-full min-w-0 items-center gap-2 rounded-md px-2.5 py-1.5 text-start text-flow-meta transition-colors hover:bg-[var(--flow-hover)] disabled:cursor-default disabled:opacity-70 disabled:hover:bg-[var(--flow-input-bg)] ${className ?? ''}`}
        style={{
          color: picked.length > 0 ? 'var(--flow-text)' : 'var(--flow-text-muted)',
          background: 'var(--flow-input-bg)',
          border: '1px solid var(--flow-border-control)',
        }}
      >
        {picked.length === 1 && picked[0]?.icon}
        <span className="min-w-0 flex-1 truncate">{text ?? ''}</span>
        <ChevronDown
          size={13}
          aria-hidden="true"
          className="shrink-0 opacity-60 transition-transform group-data-[state=open]:rotate-180"
        />
      </DropdownMenuTrigger>
      <DropdownMenuContent
        align="start"
        className="max-h-[260px] min-w-[var(--radix-dropdown-menu-trigger-width)] overflow-y-auto"
        style={{
          background: 'var(--flow-card)',
          border: '1px solid var(--flow-border)',
          boxShadow: 'var(--flow-shadow)',
        }}
      >
        {options.map((option) => {
          const isPicked = values.includes(option.value);
          return (
            <DropdownMenuItem
              key={option.value}
              role="menuitemcheckbox"
              aria-checked={isPicked}
              onSelect={(event) => {
                event.preventDefault();
                onChange(
                  isPicked
                    ? values.filter((v) => v !== option.value)
                    : options
                        .map((o) => o.value)
                        .filter((v) => v === option.value || values.includes(v))
                );
              }}
              aria-label={option.prefix ? optionText(option) : undefined}
              textValue={optionText(option)}
              className="text-flow-meta"
              style={{ color: 'var(--flow-text)' }}
            >
              {option.icon}
              <OptionLabel label={option.label} prefix={option.prefix} />
              {isPicked && <Check size={13} aria-hidden="true" className="shrink-0" />}
            </DropdownMenuItem>
          );
        })}
      </DropdownMenuContent>
    </DropdownMenu>
  );
};

export default FlowSelect;
