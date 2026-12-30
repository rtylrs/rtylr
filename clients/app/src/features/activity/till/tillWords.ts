import { useMemo } from 'react';
import { useTranslation } from 'react-i18next';
import type { HistoryWords } from '@voxire/utils/pos-history';

const OTHER_REASON = 'other';

/** The Portal's strings for the lines it shares with the till. */
export function useTillWords(): HistoryWords {
  const { t, i18n } = useTranslation();
  const language = i18n.language;
  return useMemo(() => {
    const date = new Intl.DateTimeFormat(`${language}-u-nu-latn`, {
      dateStyle: 'medium',
      timeStyle: 'short',
    });
    return {
      text: (key, options) => t(`posHistory.${key}`, options ?? {}),
      reason: (list, code) => {
        if (code === OTHER_REASON) return t('posHistory.otherReason');
        const key = `settings.reasons.builtIn.${list}.${code}`;
        return /^[a-z_]+$/.test(code) && i18n.exists(key) ? t(key) : null;
      },
      setting: (name) => t(`posHistory.settings.${name}`),
      when: (iso) => {
        const at = new Date(iso);
        return Number.isNaN(at.getTime()) ? iso : date.format(at);
      },
    };
  }, [t, i18n, language]);
}
