import { useMemo } from 'react';
import { useTranslation } from 'react-i18next';
import type { HistoryWords, NamedSetting } from '@voxire/utils/pos-history';
import { builtInReasonKey } from '../../shared/services/reasons/reasonChoice';
import { formatDate } from '../../shared/utils/format';

/** The settings that already have their label on the till's Settings screen. */
const SETTING_LABELS: Partial<Record<NamedSetting, string>> = {
  business_profile: 'settings.experience.workflow',
  theme: 'settings.experience.defaultTheme',
  receipt_footer: 'settings.receipt.footer',
  tables: 'settings.features.tables',
  kitchen_display: 'settings.features.kitchenDisplay',
  modifiers: 'settings.features.modifiers',
  combos: 'settings.features.combos',
  tips: 'settings.features.tips',
  gift_cards: 'settings.features.giftCards',
  customers: 'settings.features.customers',
  inventory: 'settings.features.inventory',
  cash_drawer: 'settings.features.cashDrawer',
};

/** The till's strings for the History lines it shares with the Portal. */
export function useHistoryWords(): HistoryWords {
  const { t, i18n } = useTranslation();
  const language = i18n.language;
  return useMemo(
    () => ({
      text: (key, options) => t(`history.${key}`, options ?? {}),
      reason: (list, code) => {
        const key = builtInReasonKey(list, code);
        return key ? t(key) : null;
      },
      setting: (name) => t(SETTING_LABELS[name] ?? `history.settings.${name}`),
      when: (iso) => formatDate(iso, language),
    }),
    [t, language]
  );
}
