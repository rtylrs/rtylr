import { describe, expect, it } from 'vitest';
import i18n, { switchLanguage } from '../../test/i18n';
import { buildDiscountRequest } from '../../features/discount/discountWorkflow';
import { ApiError } from '@voxire/voxie/pos/orders/refunds/v1/client';
import { TranslatableError, errorText, refusalText } from './translatableError';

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

describe('refusalText', () => {
  const refusals = [
    ['Your POS settings do not allow voids', 'pinSettings.noVoids'],
    ['Your POS settings do not allow refunds', 'pinSettings.noRefunds'],
    ['You cannot apply discounts', 'pinSettings.noDiscounts'],
    ['Discount exceeds your allowed limit', 'pinSettings.overLimit'],
    ['Your discount limit is 0', 'pinSettings.zeroLimit'],
    ['Your PIN is not set up at this location', 'pinSettings.notHere'],
    ['PIN sign-in has expired: enter your PIN again', 'pinSettings.signInAgain'],
    ['Invalid PIN sign-in', 'pinSettings.signInAgain'],
  ] as const;

  it.each(['en', 'ar', 'fr'] as const)("translates the PIN user's refusals in %s", async (language) => {
    await switchLanguage(language);
    for (const [message, key] of refusals) {
      // As the generated clients throw it: the server's text is in the JSON body.
      const refused = new ApiError(403, JSON.stringify({ error: 'forbidden', message }));
      const text = refusalText(refused, t);
      expect(text).toBe(i18n.t(key));
      expect(text).not.toBe(key);
      expect(errorText(refused, t, 'refund.failed')).toBe(text);
    }
  });

  it('leaves other errors alone', () => {
    expect(refusalText(new ApiError(403, JSON.stringify({ message: 'Order is locked' })), t)).toBeUndefined();
    expect(refusalText(new ApiError(403, 'Your POS settings do not allow voids'), t)).toBeUndefined();
    expect(refusalText(new Error('toString'), t)).toBeUndefined();
    expect(refusalText('Your POS settings do not allow voids', t)).toBeUndefined();
  });
});
