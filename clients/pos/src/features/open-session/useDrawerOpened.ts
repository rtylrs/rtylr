import { useTranslation } from 'react-i18next';
import { useCashDrawerStore } from '../../shared/stores/cashDrawerStore';
import { useRegisterSessionStore } from '../../shared/stores/registerSessionStore';
import { formatClockTime } from '../../shared/utils/format';
import { localDate } from '../day-summary/cashDrawerSummary';

/** The till's calendar day and clock time, for example "2026-12-05 09:30 AM". */
export function drawerOpenedText(openedAt: string | undefined, language: string): string | undefined {
  const at = openedAt ? new Date(openedAt) : null;
  if (!at || Number.isNaN(at.getTime())) return undefined;
  return `${localDate(at)} ${formatClockTime(at, language)}`;
}

/** When the drawer in use was opened: its day, and the text to show. */
export function useDrawerOpened(): { day?: string; text?: string } {
  const { i18n } = useTranslation();
  const active = useRegisterSessionStore((s) => s.activeSession);
  // A date that came later is kept with the drawer, not in the session in use.
  const stored = useCashDrawerStore((s) => (s.sessionId === active?.id ? s.openedAt : undefined));
  const openedAt = active?.openedAt ?? (active ? stored : undefined);
  const text = drawerOpenedText(openedAt, i18n.language);
  return openedAt && text ? { day: localDate(new Date(openedAt)), text } : {};
}
