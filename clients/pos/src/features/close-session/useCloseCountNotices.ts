import { useEffect } from 'react';
import { useTranslation } from 'react-i18next';
import { toast } from 'sonner';
import { useEmployeeSessionStore, type Employee } from '../../shared/stores/employeeSessionStore';
import {
  useSessionCloseQueueStore,
  type CloseCountNotice,
  type CountDifference,
} from '../../shared/stores/sessionCloseQueueStore';
import { formatCurrency, formatDate, formatTime } from '../../shared/utils/format';

const CHECKS_COUNTS = ['manager', 'admin', 'owner'];

/** Keeps an amount, a name or a time in one piece inside text of the other direction. */
const isolated = (text: string): string => `\u2068${text}\u2069`;

/** The cashier who counted and a manager see it; one without a person is for everybody. */
function isFor({ userId }: CloseCountNotice, employee: Employee | null): boolean {
  if (!employee) return false;
  return !userId || userId === employee.id || CHECKS_COUNTS.includes(employee.role.toLowerCase());
}

function countedWhen(iso: string, language: string): string {
  const today = new Date(iso).toDateString() === new Date().toDateString();
  return today ? formatTime(iso, language) : formatDate(iso, language);
}

/**
 * Shows every close the server had recorded with another count, on whatever
 * screen a signed-in person is, until somebody dismisses it. It comes back
 * after a reload and at the next sign-in.
 */
export function useCloseCountNotices(): void {
  const { t, i18n } = useTranslation();
  const notices = useSessionCloseQueueStore((s) => s.countNotices);
  const dismiss = useSessionCloseQueueStore((s) => s.dismissCountNotice);
  const employee = useEmployeeSessionStore((s) => s.employee);

  useEffect(() => {
    const list = (differences: CountDifference[], which: 'sent' | 'recorded'): string =>
      differences
        .map(({ currency, [which]: amount }) =>
          amount === null ? t('closeSession.notCounted', { currency }) : isolated(formatCurrency(amount, currency))
        )
        .join(' · ');
    const describe = ({ differences, cashierName, countedAt }: Extract<CloseCountNotice, { replayed?: false }>): string => {
      const counts = { recorded: list(differences, 'recorded'), sent: list(differences, 'sent') };
      if (!cashierName || !countedAt) return t('closeSession.otherCount', counts);
      const when = isolated(countedWhen(countedAt, i18n.language));
      return t('closeSession.otherCountBy', { ...counts, name: isolated(cashierName), when });
    };
    for (const notice of notices.filter((each) => isFor(each, employee))) {
      // A blind replay says nothing about whether the two counts differed.
      if (notice.replayed) continue;
      toast.warning(t('closeSession.otherCountTitle'), {
        id: notice.id,
        description: describe(notice),
        duration: Infinity,
        // Only the button, so a swipe or a change of business never counts as read.
        dismissible: false,
        action: { label: t('closeSession.otherCountSeen'), onClick: () => dismiss(notice.id) },
      });
    }
    // Another business's notices leave with its queue, and one person's with their sign-in.
    return () => {
      const kept = useSessionCloseQueueStore.getState().countNotices;
      const now = useEmployeeSessionStore.getState().employee;
      notices
        .filter((notice) => !isFor(notice, now) || !kept.some(({ id }) => id === notice.id))
        .forEach(({ id }) => toast.dismiss(id));
    };
  }, [notices, dismiss, employee, t, i18n.language]);

  useEffect(
    () => () => useSessionCloseQueueStore.getState().countNotices.forEach(({ id }) => toast.dismiss(id)),
    []
  );
}
