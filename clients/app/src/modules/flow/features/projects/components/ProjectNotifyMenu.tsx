import React, { useCallback, useRef, useState } from 'react';
import { useTranslation } from 'react-i18next';
import { AtSign, Bell, BellOff, BellRing, Check } from 'lucide-react';
import { toast } from 'sonner';
import { Popover, PopoverContent, PopoverTrigger } from '@voxire/ui';
import {
  LEVELS,
  type Level,
  useProjectLevel,
  useSetNotificationLevel,
} from '../../../../../shared/hooks/queries/useNotificationTargeting';

const ICONS: Record<Level, typeof Bell> = {
  all: BellRing,
  default: Bell,
  mentions: AtSign,
  mute: BellOff,
};

/**
 * How much of a project the signed-in person hears about: every task, the
 * usual (their own tasks and the ones they follow), only mentions and
 * assignments, or only assignments. The bell shows the choice at a glance.
 */
const ProjectNotifyMenu = ({ projectId }: { projectId: string }): React.JSX.Element => {
  const { t, i18n } = useTranslation();
  const level = useProjectLevel(projectId);
  const setLevel = useSetNotificationLevel();
  const [open, setOpen] = useState(false);
  const triggerRef = useRef<HTMLButtonElement>(null);
  const menuRef = useRef<HTMLDivElement>(null);
  const Icon = ICONS[level];

  const items = (): HTMLButtonElement[] =>
    Array.from(
      menuRef.current?.querySelectorAll<HTMLButtonElement>('[role="menuitemradio"]') ?? []
    );

  const close = useCallback((restore: boolean) => {
    setOpen(false);
    if (restore) triggerRef.current?.focus();
  }, []);

  // Focus lands on the current choice, so Enter keeps it and arrows move on.
  const focusCurrent = (e: Event) => {
    e.preventDefault();
    const list = items();
    (list.find((el) => el.getAttribute('aria-checked') === 'true') ?? list[0])?.focus();
  };

  const choose = (next: Level) => {
    close(true);
    if (next === level) return;
    setLevel.mutate(
      { app: 'flow', scopeType: 'project', scopeId: projectId, level: next },
      {
        onSuccess: () => toast.success(t(`flow.notifyLevel.saved.${next}`)),
        onError: () => toast.error(t('flow.notifyLevel.failed')),
      }
    );
  };

  const onMenuKeyDown = (e: React.KeyboardEvent<HTMLDivElement>) => {
    if (e.key === 'Escape') {
      e.preventDefault();
      e.stopPropagation();
      close(true);
      return;
    }
    // The menu is drawn outside the header, so Tab carries on from the bell.
    if (e.key === 'Tab') {
      close(true);
      return;
    }
    const list = items();
    const at = list.indexOf(document.activeElement as HTMLButtonElement);
    let next = -1;
    if (e.key === 'ArrowDown') next = (at + 1) % list.length;
    else if (e.key === 'ArrowUp') next = (at - 1 + list.length) % list.length;
    else if (e.key === 'Home') next = 0;
    else if (e.key === 'End') next = list.length - 1;
    if (next < 0) return;
    e.preventDefault();
    list[next]?.focus();
  };

  const label = t('flow.notifyLevel.button', { level: t(`flow.notifyLevel.${level}.title`) });

  return (
    <Popover open={open} onOpenChange={setOpen}>
      <PopoverTrigger asChild>
        <button
          ref={triggerRef}
          type="button"
          onKeyDown={(e) => {
            if (e.key === 'ArrowDown' && !open) {
              e.preventDefault();
              setOpen(true);
            }
          }}
          aria-haspopup="menu"
          aria-label={label}
          title={label}
          className="h-11 w-11 md:h-7 md:w-7 rounded-sm flex items-center justify-center hover:bg-[var(--flow-hover)] transition-colors"
          style={{
            color: level === 'default' ? 'var(--flow-text-dim)' : 'var(--accent-on-muted)',
            background: level === 'default' ? undefined : 'var(--accent-muted)',
          }}
        >
          <Icon size={13} aria-hidden="true" />
        </button>
      </PopoverTrigger>
      <PopoverContent
        ref={menuRef}
        role="menu"
        dir={i18n?.dir?.()}
        align="end"
        collisionPadding={12}
        onOpenAutoFocus={focusCurrent}
        aria-label={t('flow.notifyLevel.menu')}
        onKeyDown={onMenuKeyDown}
        className="w-[280px] max-w-[calc(100vw-1.5rem)] rounded-lg py-1"
        style={{
          background: 'var(--flow-card)',
          border: '1px solid var(--flow-border)',
          boxShadow: 'var(--flow-shadow)',
        }}
      >
        <p
          className="px-3 pt-1.5 pb-1 text-flow-meta font-semibold"
          style={{ color: 'var(--flow-text-dim)' }}
        >
          {t('flow.notifyLevel.menu')}
        </p>
        {LEVELS.map((option) => {
          const OptionIcon = ICONS[option];
          const checked = option === level;
          return (
            <button
              key={option}
              type="button"
              role="menuitemradio"
              aria-checked={checked}
              tabIndex={-1}
              onClick={() => choose(option)}
              className="w-full text-start px-3 py-2 flex items-start gap-2.5 hover:bg-[var(--flow-hover)] focus-visible:bg-[var(--flow-hover)]"
              style={{ color: 'var(--flow-text)' }}
            >
              <OptionIcon
                size={14}
                aria-hidden="true"
                className="mt-0.5 shrink-0"
                style={{ color: 'var(--flow-text-dim)' }}
              />
              <span className="min-w-0 flex-1">
                <span className="block text-flow-meta font-medium">
                  {t(`flow.notifyLevel.${option}.title`)}
                </span>
                <span className="block text-flow-meta" style={{ color: 'var(--flow-text-dim)' }}>
                  {t(`flow.notifyLevel.${option}.description`)}
                </span>
              </span>
              <Check
                size={13}
                aria-hidden="true"
                className="mt-0.5 shrink-0"
                style={{ visibility: checked ? 'visible' : 'hidden', color: 'var(--accent)' }}
              />
            </button>
          );
        })}
      </PopoverContent>
    </Popover>
  );
};

export default ProjectNotifyMenu;
