import React, { useEffect, useMemo, useState } from 'react';
import { useNavigate } from 'react-router-dom';
import { useTranslation } from 'react-i18next';
import { useShortcutStore } from '../stores/shortcutStore';
import { useSettingsStore } from '../stores/settingsStore';
import type { POSFeatureKey } from '../stores/settingsStore';
import { FLAG_KEYS, useFeatureFlag } from '@voxire/config';

interface Command {
  id: string;
  label: string;
  shortcut?: string;
  action: () => void;
  category?: string;
  feature?: POSFeatureKey;
  /** Shown only while the POS Register flag is on. */
  register?: boolean;
}

const CommandPalette: React.FC = () => {
  const open = useShortcutStore((s) => s.commandOpen);
  const setOpen = useShortcutStore((s) => s.setCommand);
  const navigate = useNavigate();
  const { t } = useTranslation();
  const [query, setQuery] = useState('');
  const features = useSettingsStore((s) => s.features);
  const registerEnabled = useFeatureFlag(FLAG_KEYS.APP_POS_REGISTER);
  const businessProfile = useSettingsStore((s) => s.businessProfile);

  const navigateCategory = t('shared.commandPalette.navigate');
  const commands: Command[] = useMemo(
    () => [
      { id: 'nav-pos', label: t('shared.commandPalette.goTerminal'), category: navigateCategory, action: () => navigate('/') },
      {
        id: 'nav-menu',
        label:
          businessProfile === 'retail'
            ? t('shared.commandPalette.goProducts')
            : t('shared.commandPalette.goMenuItems'),
        category: navigateCategory,
        action: () => navigate('/menu'),
      },
      {
        id: 'nav-orders',
        label: t('shared.commandPalette.goOrders'),
        category: navigateCategory,
        action: () => navigate('/orders'),
      },
      {
        id: 'nav-tables',
        label: t('shared.commandPalette.goTables'),
        category: navigateCategory,
        action: () => navigate('/tables'),
        feature: 'tables',
      },
      {
        id: 'nav-combos',
        label: t('shared.commandPalette.goCombos'),
        category: navigateCategory,
        action: () => navigate('/combos'),
        feature: 'combos',
      },
      {
        id: 'nav-modifiers',
        label: t('shared.commandPalette.goModifiers'),
        category: navigateCategory,
        action: () => navigate('/modifiers'),
        feature: 'modifiers',
      },
      {
        id: 'nav-gift',
        label: t('shared.commandPalette.goGiftCards'),
        category: navigateCategory,
        action: () => navigate('/gift-cards'),
        feature: 'giftCards',
      },
      {
        id: 'nav-kds',
        label: t('shared.commandPalette.kitchenDisplay'),
        category: navigateCategory,
        action: () => navigate('/kds'),
        feature: 'kitchenDisplay',
      },
      {
        id: 'nav-customer',
        label: t('shared.commandPalette.customerLookup'),
        category: navigateCategory,
        action: () => navigate('/customer-lookup'),
        feature: 'customers',
      },
      {
        id: 'nav-receipts',
        label: t('shared.commandPalette.receipts'),
        category: navigateCategory,
        action: () => navigate('/receipts'),
      },
      {
        id: 'nav-day',
        label: t('shared.commandPalette.daySummary'),
        category: navigateCategory,
        action: () => navigate('/day-summary'),
      },
      {
        id: 'nav-history',
        label: t('shared.commandPalette.history'),
        category: navigateCategory,
        action: () => navigate('/history'),
        register: true,
      },
      {
        id: 'nav-close-session',
        label: t('shared.commandPalette.closeSession'),
        category: navigateCategory,
        action: () => navigate('/close-session'),
      },
      {
        id: 'nav-offline',
        label: t('shared.commandPalette.offlineQueue'),
        category: navigateCategory,
        action: () => navigate('/offline'),
      },
      {
        id: 'nav-settings',
        label: t('shared.commandPalette.settings'),
        category: navigateCategory,
        action: () => navigate('/settings'),
      },
      {
        id: 'nav-held',
        label: t('shared.commandPalette.heldOrders'),
        category: navigateCategory,
        action: () => navigate('/held-orders'),
      },
      {
        id: 'nav-cashdrop',
        label: registerEnabled ? t('shared.commandPalette.register') : t('shared.commandPalette.cashDrop'),
        category: navigateCategory,
        action: () => navigate(registerEnabled ? '/register' : '/cash-drop'),
        feature: 'cashDrawer',
      },
      {
        id: 'nav-inventory',
        label: t('shared.commandPalette.inventory'),
        category: navigateCategory,
        action: () => navigate('/inventory'),
        feature: 'inventory',
      },
      {
        id: 'nav-products',
        label: t('shared.commandPalette.productQuickEdit'),
        category: navigateCategory,
        action: () => navigate('/products/quick'),
        feature: 'inventory',
      },
      {
        id: 'nav-override',
        label: t('shared.commandPalette.managerActions'),
        category: navigateCategory,
        action: () => navigate('/override'),
      },
      {
        id: 'nav-staff',
        label: t('shared.commandPalette.staff'),
        category: navigateCategory,
        action: () => navigate('/staff'),
      },
    ],
    [businessProfile, navigate, navigateCategory, registerEnabled, t]
  );

  const availableCommands = commands.filter(
    (command) => (!command.feature || features[command.feature]) && (!command.register || registerEnabled)
  );
  const filtered = query
    ? availableCommands.filter((c) => c.label.toLowerCase().includes(query.toLowerCase()))
    : availableCommands;

  useEffect(() => {
    if (!open) setQuery('');
  }, [open]);

  useEffect(() => {
    // Attach the Escape listener only while the palette is open instead of
    // keeping a global keydown handler alive for the app's lifetime.
    if (!open) return;
    const onKey = (e: KeyboardEvent) => {
      if (e.key === 'Escape') {
        setOpen(false);
      }
    };
    window.addEventListener('keydown', onKey);
    return () => window.removeEventListener('keydown', onKey);
  }, [open, setOpen]);

  if (!open) return null;
  return (
    <div
      className="fixed inset-0 z-50 flex items-start justify-center pt-24 bg-black/60 backdrop-blur-sm px-4"
      onClick={() => setOpen(false)}
      role="dialog"
      aria-modal="true"
    >
      <div
        className="w-full max-w-lg rounded-2xl bg-pos-card border border-pos-border overflow-hidden shadow-2xl"
        onClick={(e) => e.stopPropagation()}
      >
        <input
          autoFocus
          value={query}
          onChange={(e) => setQuery(e.target.value)}
          placeholder={t('shared.commandPalette.placeholder')}
          className="w-full h-14 px-5 bg-transparent border-b border-pos-border text-pos-text text-base outline-none"
        />
        <div className="max-h-80 overflow-y-auto">
          {filtered.length === 0 ? (
            <div className="p-6 text-center text-sm text-pos-muted">
              {t('shared.commandPalette.empty')}
            </div>
          ) : (
            filtered.map((c) => (
              <button
                key={c.id}
                className="w-full text-start px-5 py-3 hover:bg-white/8 flex items-center justify-between text-sm text-pos-text"
                onClick={() => {
                  setOpen(false);
                  c.action();
                }}
              >
                <span>{c.label}</span>
                {c.category && (
                  <span className="text-[10px] text-pos-muted uppercase">{c.category}</span>
                )}
              </button>
            ))
          )}
        </div>
      </div>
    </div>
  );
};

export default CommandPalette;
