import React from 'react';
import { useTranslation } from 'react-i18next';
import { useShortcutStore } from '../stores/shortcutStore';

const SHORTCUTS: { keys: string; labelKey: string }[] = [
  { keys: 'Cmd/Ctrl + K', labelKey: 'shared.help.commandPalette' },
  { keys: 'Enter', labelKey: 'shared.help.charge' },
  { keys: 'Esc', labelKey: 'shared.help.closeModal' },
  { keys: 'F1', labelKey: 'shared.help.showHelp' },
  { keys: 'F2', labelKey: 'shared.help.applyDiscount' },
  { keys: 'F3', labelKey: 'shared.help.refundOrder' },
];

const HelpOverlay: React.FC = () => {
  const { t } = useTranslation();
  const open = useShortcutStore((s) => s.helpOpen);
  const setHelp = useShortcutStore((s) => s.setHelp);
  if (!open) return null;
  return (
    <div
      className="fixed inset-0 z-50 flex items-center justify-center bg-black/60 backdrop-blur-sm p-4"
      onClick={() => setHelp(false)}
      role="dialog"
      aria-modal="true"
    >
      <div
        className="w-full max-w-md rounded-2xl bg-pos-card border border-pos-border p-5 space-y-4"
        onClick={(e) => e.stopPropagation()}
      >
        <div>
          <h2 className="text-lg font-bold text-pos-text">{t('shared.help.title')}</h2>
          <p className="text-xs text-pos-muted mt-1">{t('shared.help.subtitle')}</p>
        </div>
        <ul className="space-y-1.5">
          {SHORTCUTS.map((s) => (
            <li
              key={s.keys}
              className="flex justify-between items-center p-2.5 rounded-lg bg-white/5"
            >
              <span className="text-sm text-pos-text">{t(s.labelKey)}</span>
              <kbd className="text-xs font-mono px-2 py-1 rounded bg-white/10 text-pos-muted border border-pos-border">
                {s.keys}
              </kbd>
            </li>
          ))}
        </ul>
        <button
          onClick={() => setHelp(false)}
          className="w-full h-11 rounded-lg bg-pos-text text-pos-bg font-bold"
        >
          {t('common.close')}
        </button>
      </div>
    </div>
  );
};

export default HelpOverlay;
