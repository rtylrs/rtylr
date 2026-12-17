import React, { useId, useState } from 'react';
import { useTranslation } from 'react-i18next';
import { plainDecimal } from '../../../../shared/lib/decimalInput';
import { resolveMinorUnits, valueAtRate } from '../../../../shared/lib/minorUnits';
import Modal from '../../shared/components/Modal';
import type { ExpenseCategory } from '../../shared/services/financeApi';
import { useReviewRegisterExpense } from '../../shared/hooks/queries/useExpenses';
import { ghostBtn, inputStyle, labelStyle, primaryBtn } from '../../shared/lib/tokens';
import type { ExpenseDetail, RegisterDetails } from './useExpenseById';
import { formatExact, isolateLtr } from './expenseDisplay';

/**
 * The typed rate in the only form the server reads one in, a plain decimal
 * above zero, or undefined. A comma before exactly three digits may be a
 * thousands comma, and reading 89,500 as 89.5 would make the expense worth a
 * thousand times too much, so it is refused.
 */
function parseRate(typed: string): string | undefined {
  if (/,[\d٠-٩۰-۹]{3}$/.test(typed.trim())) return undefined;
  const rate = plainDecimal(typed);
  return /^\d+(\.\d+)?$/.test(rate) && Number(rate) > 0 ? rate : undefined;
}

interface CorrectExpenseModalProps {
  expense: ExpenseDetail;
  register: RegisterDetails;
  categories: ExpenseCategory[];
  onClose: () => void;
}

/**
 * Corrects what a cashier wrote about an expense, never what was paid. Mounted
 * when opened, so the form starts from the expense as it then is and keeps the
 * version it was opened with.
 */
const CorrectExpenseModal: React.FC<CorrectExpenseModalProps> = ({
  expense,
  register,
  categories,
  onClose,
}) => {
  const { t } = useTranslation('financeCommon');
  const formId = useId();
  const review = useReviewRegisterExpense();
  const [version] = useState(expense.reviewVersion ?? 0);
  const [categoryId, setCategoryId] = useState(expense.categoryId ?? null);
  const [description, setDescription] = useState(expense.description);
  const [vendor, setVendor] = useState(expense.vendor ?? '');
  const [reference, setReference] = useState(expense.reference ?? '');
  const [rate, setRate] = useState(expense.exchangeRate ?? '');
  const [reason, setReason] = useState('');
  const [tried, setTried] = useState(false);

  const foreign = !!expense.originalCurrency;
  const paid = expense.originalAmount ?? expense.amount;
  const parsedRate = parseRate(rate);
  const rateChanged = foreign && (parsedRate ?? rate.trim()) !== (expense.exchangeRate ?? '');
  const rateInvalid = foreign && parsedRate === undefined && (register.needsRate || rateChanged);
  const descriptionMissing = !description.trim();
  const reasonMissing = !reason.trim();

  const submit = (event: React.FormEvent): void => {
    event.preventDefault();
    setTried(true);
    if (descriptionMissing || reasonMissing || rateInvalid || review.isPending) return;
    review.mutate(
      {
        id: expense.id,
        version,
        correction: {
          categoryId,
          description: description.trim(),
          vendor: vendor.trim(),
          reference: reference.trim(),
          ...(rateChanged && { exchangeRate: parsedRate }),
          reason: reason.trim(),
        },
      },
      {
        onSuccess: onClose,
        onError: (error) => {
          // The form describes an expense that has changed since. Sending it
          // again would undo a review this manager has not seen.
          if ((error as { code?: unknown }).code === 'expense_review_stale') onClose();
        },
      }
    );
  };

  const field = (name: string): string => `${formId}-${name}`;
  const problem = (name: string, message: string): React.ReactNode => (
    <p
      id={field(`${name}-problem`)}
      role="alert"
      style={{ margin: '4px 0 0', fontSize: 12, color: 'var(--finance-danger)' }}
    >
      {message}
    </p>
  );
  const invalid = (name: string, isInvalid: boolean) =>
    isInvalid && tried
      ? { 'aria-invalid': true, 'aria-describedby': field(`${name}-problem`) }
      : {};

  return (
    <Modal
      open
      onClose={onClose}
      title={t('financeExpenses.register.correctTitle')}
      footer={
        <>
          <button type="button" style={ghostBtn} onClick={onClose} disabled={review.isPending}>
            {t('financeCommon.cancel')}
          </button>
          <button type="submit" form={formId} style={primaryBtn} disabled={review.isPending}>
            {review.isPending ? t('financeCommon.saving') : t('financeExpenses.register.save')}
          </button>
        </>
      }
    >
      <form
        id={formId}
        onSubmit={submit}
        noValidate
        style={{ display: 'flex', flexDirection: 'column', gap: 14 }}
      >
        <p style={{ margin: 0, fontSize: 13, color: 'var(--hub-text-muted)' }}>
          {t('financeExpenses.register.correctIntro', {
            paid: isolateLtr(formatExact(paid, expense.originalCurrency || register.baseCurrency)),
          })}
        </p>
        {foreign && (
          <div>
            <label style={labelStyle} htmlFor={field('rate')}>
              {t('financeExpenses.register.rateLabel', {
                base: register.baseCurrency,
                currency: expense.originalCurrency,
              })}
            </label>
            <input
              id={field('rate')}
              value={rate}
              onChange={(e) => setRate(e.target.value)}
              inputMode="decimal"
              dir="ltr"
              autoComplete="off"
              style={{ ...inputStyle, marginTop: 6 }}
              {...invalid('rate', rateInvalid)}
            />
            {tried && rateInvalid
              ? problem('rate', t('financeExpenses.reviewRefused.invalidRate'))
              : parsedRate !== undefined &&
                rateChanged && (
                  <p style={{ margin: '4px 0 0', fontSize: 12, color: 'var(--hub-text-dim)' }}>
                    {t('financeExpenses.register.valuePreview', {
                      value: isolateLtr(
                        formatExact(
                          Number(
                            valueAtRate(paid, parsedRate, resolveMinorUnits(register.baseCurrency))
                          ),
                          register.baseCurrency
                        )
                      ),
                    })}
                  </p>
                )}
          </div>
        )}
        <div>
          <label style={labelStyle} htmlFor={field('category')}>
            {t('financeExpenses.category')}
          </label>
          <select
            id={field('category')}
            value={categoryId ?? ''}
            onChange={(e) => setCategoryId(e.target.value === '' ? null : Number(e.target.value))}
            style={{ ...inputStyle, marginTop: 6 }}
          >
            <option value="">{t('financeExpenses.uncategorized')}</option>
            {categories.map((c) => (
              <option key={c.id} value={c.id}>
                {c.name}
              </option>
            ))}
          </select>
        </div>
        <div>
          <label style={labelStyle} htmlFor={field('description')}>
            {t('financeExpenses.description')}
          </label>
          <input
            id={field('description')}
            value={description}
            onChange={(e) => setDescription(e.target.value)}
            maxLength={500}
            style={{ ...inputStyle, marginTop: 6 }}
            {...invalid('description', descriptionMissing)}
          />
          {tried &&
            descriptionMissing &&
            problem('description', t('financeExpenses.register.descriptionRequired'))}
        </div>
        <div>
          <label style={labelStyle} htmlFor={field('vendor')}>
            {t('financeExpenses.register.receiptName')}
          </label>
          <input
            id={field('vendor')}
            value={vendor}
            onChange={(e) => setVendor(e.target.value)}
            maxLength={255}
            style={{ ...inputStyle, marginTop: 6 }}
          />
        </div>
        <div>
          <label style={labelStyle} htmlFor={field('reference')}>
            {t('financeExpenses.register.receiptNumber')}
          </label>
          <input
            id={field('reference')}
            value={reference}
            onChange={(e) => setReference(e.target.value)}
            maxLength={100}
            style={{ ...inputStyle, marginTop: 6 }}
          />
        </div>
        <div>
          <label style={labelStyle} htmlFor={field('reason')}>
            {t('financeExpenses.register.reason')}
          </label>
          <textarea
            id={field('reason')}
            value={reason}
            onChange={(e) => setReason(e.target.value)}
            maxLength={255}
            rows={2}
            style={{ ...inputStyle, marginTop: 6, resize: 'vertical', fontFamily: 'inherit' }}
            {...invalid('reason', reasonMissing)}
          />
          {tried &&
            reasonMissing &&
            problem('reason', t('financeExpenses.register.reasonRequired'))}
        </div>
      </form>
    </Modal>
  );
};

export default CorrectExpenseModal;
