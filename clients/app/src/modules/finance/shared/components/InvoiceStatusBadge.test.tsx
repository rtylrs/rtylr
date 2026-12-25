import { render, screen } from '@testing-library/react';
import { describe, expect, it } from 'vitest';
import InvoiceStatusBadge from './InvoiceStatusBadge';
import { initTestI18n } from '../testing/i18n';

const labels = {
  en: { Draft: 'Draft', Sent: 'Sent', Paid: 'Paid', Overdue: 'Overdue', Cancelled: 'Cancelled' },
  ar: { Draft: 'مسودة', Sent: 'مرسلة', Paid: 'مدفوعة', Overdue: 'متأخرة', Cancelled: 'ملغاة' },
  fr: {
    Draft: 'Brouillon',
    Sent: 'Envoyée',
    Paid: 'Payée',
    Overdue: 'En retard',
    Cancelled: 'Annulée',
  },
} as const;

describe('InvoiceStatusBadge', () => {
  it.each(Object.entries(labels))('names every status in %s', async (lang, byStatus) => {
    await initTestI18n(lang);
    for (const [status, label] of Object.entries(byStatus)) {
      const { unmount } = render(<InvoiceStatusBadge status={status as keyof typeof byStatus} />);
      expect(screen.getByText(label)).toBeInTheDocument();
      unmount();
    }
  });
});
