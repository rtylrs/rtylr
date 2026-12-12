import { describe, expect, it } from 'vitest';
import i18n, { switchLanguage } from '../../test/i18n';
import { buildDiscountRequest } from '../../features/discount/discountWorkflow';
import { TranslatableError, errorText } from './translatableError';

const t = (key: string): string => i18n.t(key);

describe('errorText', () => {
  it('shows a cashier-fixable error in the cashier language', async () => {
    await switchLanguage('ar');
    const error = new TranslatableError('Enter a refund amount greater than zero.', 'refund.errors.amountRequired');
    expect(errorText(error, t, 'refund.failed')).toBe('أدخل مبلغ استرداد أكبر من صفر.');
    expect(error.message).toBe('Enter a refund amount greater than zero.');
  });

  it('gives a workflow validation error a key that resolves', async () => {
    await switchLanguage('ar');
    let thrown: unknown;
    try {
      buildDiscountRequest({ orderId: '12', mode: 'percent', valueInput: '150' });
    } catch (error) {
      thrown = error;
    }
    expect(errorText(thrown, t, 'discount.failed')).toBe('لا يمكن أن يتجاوز الخصم بالنسبة المئوية 100٪.');
  });

  it("shows a server's message as sent", () => {
    expect(errorText(new Error('Order is locked'), t, 'refund.failed')).toBe('Order is locked');
  });

  it('falls back when there is nothing to show', async () => {
    await switchLanguage('fr');
    expect(errorText('boom', t, 'refund.failed')).toBe(i18n.t('refund.failed'));
    expect(errorText(new Error(''), t, 'refund.failed')).toBe(i18n.t('refund.failed'));
  });
});
