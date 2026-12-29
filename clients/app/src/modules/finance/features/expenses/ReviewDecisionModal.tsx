import { GuideMarker } from '@voxire/guide';
import React, { useId, useState } from 'react';
import { useTranslation } from 'react-i18next';
import Modal from '../../shared/components/Modal';
import {
  useReviewRegisterExpense,
  type RegisterExpenseDecision,
} from '../../shared/hooks/queries/useExpenses';
import { useSettleAccounts } from '../../shared/hooks/useSettleAccounts';
import { ghostBtn, inputStyle, labelStyle, primaryBtn } from '../../shared/lib/tokens';
import type { ExpenseDetail, RegisterDetails } from './useExpenseById';
import { formatExact, isolateLtr, reviewMovedOn } from './expenseDisplay';
import { parseRate } from './registerRate';
import RegisterRateField from './RegisterRateField';

interface ReviewDecisionModalProps {
  action: RegisterExpenseDecision['action'];
  expense: ExpenseDetail;
  register: RegisterDetails;
  onClose: () => void;
}

/**
 * Rejects a till expense, or settles or writes off a rejected one, after saying
 * what that does. Mounted when opened, so it keeps the version it was opened
 * with.
 */
const ReviewDecisionModal: React.FC<ReviewDecisionModalProps> = ({
  action,
  expense,
  register,
  onClose,
}) => {
  const { t } = useTranslation('financeCommon');
  const formId = useId();
  const review = useReviewRegisterExpense();
  const [version] = useState(expense.reviewVersion ?? 0);
  const [reason, setReason] = useState('');
  const [accountId, setAccountId] = useState('');
  const [rate, setRate] = useState('');
  const [tried, setTried] = useState(false);

  const paid = expense.originalAmount ?? expense.amount;
  const currency = expense.originalCurrency || expense.currency || register.baseCurrency;
  // A loss is a cost, and reports count a cost at its value.
  const asksRate = action === 'write_off' && register.needsRate;
  const parsedRate = parseRate(rate);
  const rateInvalid = asksRate && parsedRate === undefined;
  const reasonMissing = !reason.trim();
  const settling = action === 'settle';
  const accounts = useSettleAccounts(currency, settling);

  const submit = (event: React.FormEvent): void => {
    event.preventDefault();
    setTried(true);
    if (reasonMissing || rateInvalid || review.isPending) return;
    review.mutate(
      {
        id: expense.id,
        version,
        decision: {
          action,
          reason: reason.trim(),
          ...(settling && accountId && { accountId }),
          ...(asksRate && { exchangeRate: parsedRate }),
        },
      },
      {
        onSuccess: onClose,
        onError: (error) => {
          if (reviewMovedOn(error)) onClose();
        },
      }
    );
  };

  const field = (name: string): string => `${formId}-${name}`;
  const text = `financeExpenses.register.decision.${action}`;

  return (
    <Modal
      open
      onClose={onClose}
      title={t(`${text}.title`)}
      footer={
        <>
          <button type="button" style={ghostBtn} onClick={onClose} disabled={review.isPending}>
            {t('financeCommon.cancel')}
          </button>
          <button
            type="submit"
            form={formId}
            style={settling ? primaryBtn : { ...primaryBtn, background: 'var(--finance-danger)' }}
            disabled={review.isPending}
          >
            {review.isPending ? t('financeCommon.saving') : t(`${text}.submit`)}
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
          {t(`${text}.intro`, { paid: isolateLtr(formatExact(paid, currency)) })}
          {settling ? (
            <GuideMarker topic="finance.expense.settle" className="ms-4 me-5" />
          ) : action === 'reject' ? (
            <GuideMarker topic="finance.expense.reject" className="ms-4 me-5" />
          ) : (
            <GuideMarker topic="finance.expense.write-off" className="ms-4 me-5" />
          )}{' '}
        </p>
        {settling && (
          <div>
            <label style={labelStyle} htmlFor={field('account')}>
              {t('financeExpenses.register.settleAccount')}
            </label>
            <select
              id={field('account')}
              value={accountId}
              onChange={(e) => setAccountId(e.target.value)}
              aria-describedby={field('account-hint')}
              style={{ ...inputStyle, marginTop: 6 }}
            >
              <option value="">{t('financeExpenses.register.settleCash', { currency })}</option>
              {(accounts.data ?? []).map((account) => (
                <option key={account.id} value={account.id}>
                  {account.name}
                </option>
              ))}
            </select>
            <p
              id={field('account-hint')}
              style={{ margin: '4px 0 0', fontSize: 12, color: 'var(--hub-text-dim)' }}
            >
              {t(
                accounts.isError
                  ? 'financeExpenses.register.settleAccountsUnavailable'
                  : 'financeExpenses.register.settleAccountHint',
                { currency }
              )}
            </p>
          </div>
        )}
        {asksRate && (
          <RegisterRateField
            id={field('rate')}
            value={rate}
            onChange={setRate}
            paid={paid}
            currency={currency}
            baseCurrency={register.baseCurrency}
            showProblem={tried && rateInvalid}
            showValue
          />
        )}
        <div>
          <label style={labelStyle} htmlFor={field('reason')}>
            {t('financeExpenses.register.reviewReason')}
          </label>
          <textarea
            id={field('reason')}
            value={reason}
            onChange={(e) => setReason(e.target.value)}
            maxLength={255}
            rows={2}
            style={{ ...inputStyle, marginTop: 6, resize: 'vertical', fontFamily: 'inherit' }}
            {...(tried &&
              reasonMissing && {
                'aria-invalid': true,
                'aria-describedby': field('reason-problem'),
              })}
          />
          {tried && reasonMissing && (
            <p
              id={field('reason-problem')}
              role="alert"
              style={{ margin: '4px 0 0', fontSize: 12, color: 'var(--finance-danger)' }}
            >
              {t('financeExpenses.register.reviewReasonRequired')}
            </p>
          )}
        </div>
      </form>
    </Modal>
  );
};

export default ReviewDecisionModal;
