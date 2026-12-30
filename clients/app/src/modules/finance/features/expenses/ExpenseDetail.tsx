import { GuideMarker } from '@voxire/guide';
import { GuideBeside } from '../../../../shared/components/GuideBeside';
import React from 'react';
import { useTranslation } from 'react-i18next';
import type { TFunction } from 'i18next';
import { pageTitle } from '../../shared/lib/pageTitle';
import { HelmetContainer } from '@voxire/components';
import { useNavigate, useParams } from '@tanstack/react-router';
import { useQueryClient } from '@tanstack/react-query';
import { createOneKitClient, getOneKitErrorMessage } from '@voxire/api';
import { ExpensesServiceClient } from '@voxire/voxie/finance/expenses/v1/client';
import { motion } from 'motion/react';
import { toast } from 'sonner';
import { splitRejection } from '@voxire/utils/pos-history';
import { Ban, CheckCircle, ExternalLink, Pencil, Trash2, Undo2, XCircle } from 'lucide-react';
import PageHeader from '../../shared/components/PageHeader';
import { SkeletonRow } from '../../shared/components/Skeleton';
import ReceiptUpload from '../../shared/components/ReceiptUpload';
import { useSignedAssetUrl } from '../../../../shared/hooks/useSignedAssetUrl';
import {
  useExpenseById,
  type ExpenseDetail as ExpenseData,
  type RegisterDetails,
} from './useExpenseById';
import { useDeleteExpense, useExpenseCategories } from './useExpenses';
import ConfirmDialog from '../../shared/components/ConfirmDialog';
import { formatMoney, type Currency } from '../../shared/lib/money';
import { formatDate } from '../../shared/lib/date';
import { useSettings } from '../../shared/lib/settings';
import CorrectExpenseModal from './CorrectExpenseModal';
import ReviewDecisionModal from './ReviewDecisionModal';
import {
  expenseState,
  expenseStatusStyle,
  formatExact,
  isFromRegister,
  needsRegisterReview,
} from './expenseDisplay';
import {
  useApproveExpense,
  useRejectExpense,
  useReviewRegisterExpense,
  type RegisterExpenseDecision,
} from '../../shared/hooks/queries/useExpenses';
import { cardStyle, ghostBtn, primaryBtn } from '../../shared/lib/tokens';
import { canFinancePermission } from '../../shared/lib/financePermissions';

const expensesClient = createOneKitClient(ExpensesServiceClient, 'finance');

const ExpenseDetail: React.FC = () => {
  const { t } = useTranslation('financeCommon');
  const { id } = useParams({ strict: false });
  const { data: expense, isLoading, isError, error, isFetching, refetch } = useExpenseById(id);
  const { data: categories = [] } = useExpenseCategories();
  const queryClient = useQueryClient();
  const approveMut = useApproveExpense();
  const rejectMut = useRejectExpense();
  const reviewMut = useReviewRegisterExpense();
  const [correcting, setCorrecting] = React.useState(false);
  const [deciding, setDeciding] = React.useState<RegisterExpenseDecision['action'] | null>(null);
  const [receipt, setReceipt] = React.useState<string | null>(null);
  const [savingReceipt, setSavingReceipt] = React.useState(false);
  const canApproveExpense = canFinancePermission('finance:expenses:approve');
  const canChangeExpense = canFinancePermission('finance:expenses:create');
  const navigate = useNavigate();
  const deleteMut = useDeleteExpense();
  const [confirmDelete, setConfirmDelete] = React.useState(false);
  const homeCurrency = useSettings((st) => st.currency);
  const signedApprovedReceipt = useSignedAssetUrl(
    expense && (expense.status === 'approved' || isFromRegister(expense) || !canChangeExpense)
      ? receipt
      : null,
    'original'
  );

  const category = React.useMemo(
    () =>
      expense?.categoryId == null ? undefined : categories.find((c) => c.id === expense.categoryId),
    [categories, expense]
  );

  React.useEffect(() => {
    setReceipt(expense?.receiptUrl ?? null);
  }, [expense]);

  const handleReceiptChange = async (receiptUrl: string | null): Promise<void> => {
    if (!expense || savingReceipt) return;

    setSavingReceipt(true);
    try {
      await expensesClient.updateExpense({
        id: expense.id,
        body: {
          categoryId: expense.categoryId != null ? String(expense.categoryId) : undefined,
          amount: expense.amount,
          currency: expense.currency ?? 'USD',
          description: expense.description,
          vendor: expense.vendor ?? '',
          receiptUrl: receiptUrl ?? '',
          paymentMethod: expense.paymentMethod ?? '',
          isTaxDeductible: expense.isTaxDeductible ?? false,
          taxAmount: expense.taxAmount ?? 0,
          notes: expense.notes ?? '',
          expenseDate: expense.expenseDate,
        },
      });
      setReceipt(receiptUrl);
      toast.success(t('financeExpenses.updated'));
      void queryClient.invalidateQueries({ queryKey: ['finance', 'expenses'] });
      void refetch();
    } catch (error) {
      toast.error(getOneKitErrorMessage(error, t('financeErrors.generic')));
    } finally {
      setSavingReceipt(false);
    }
  };

  if (isError && !expense) {
    return (
      <div style={{ display: 'flex', flexDirection: 'column', gap: 20 }}>
        <PageHeader
          guide="finance.expense"
          title={t('financeExpenses.detailTitle')}
          breadcrumbs={[
            { label: t('financeNav.expenses'), to: '/finance/expenses' },
            { label: id ?? '' },
          ]}
        />
        <div
          role="alert"
          style={{ ...cardStyle, padding: 20, display: 'flex', flexDirection: 'column', gap: 12 }}
        >
          <p style={{ margin: 0, fontSize: 13, color: 'var(--hub-text)' }}>
            {getOneKitErrorMessage(error, t('financeErrors.generic'))}
          </p>
          <button
            type="button"
            style={{ ...ghostBtn, alignSelf: 'flex-start' }}
            disabled={isFetching}
            onClick={() => void refetch()}
          >
            {t('financeCommon.refresh')}
          </button>
        </div>
      </div>
    );
  }

  if (isLoading || !expense) {
    return (
      <div style={{ display: 'flex', flexDirection: 'column', gap: 20 }}>
        <PageHeader
          guide="finance.expense"
          title={t('financeExpenses.detailTitle')}
          breadcrumbs={[
            { label: t('financeNav.expenses'), to: '/finance/expenses' },
            { label: id ?? '' },
          ]}
        />
        <div style={{ ...cardStyle, padding: 20 }}>
          <SkeletonRow />
        </div>
      </div>
    );
  }

  const currency = (expense.currency || homeCurrency) as Currency;
  const isPending = expense.status === 'pending';
  const isApproved = expense.status === 'approved';
  // The till recorded it, so only a manager's review changes it: the server
  // refuses the general edit, approval, rejection and delete.
  const fromRegister = isFromRegister(expense);
  const amount = (fromRegister ? formatExact : formatMoney)(expense.amount, currency);
  const toReview = needsRegisterReview(expense);
  const register = expense.register;
  const state = expenseState(expense);
  const open = toReview || expense.reviewStatus === 'approved';
  const title = expense.description || t('financeExpenses.detailTitle');

  return (
    <motion.div
      initial={{ opacity: 0, y: 4 }}
      animate={{ opacity: 1, y: 0 }}
      style={{ display: 'flex', flexDirection: 'column', gap: 20 }}
    >
      <HelmetContainer title={pageTitle(t('financeCommon.pageTitles.expenseDetail'))} />
      <PageHeader
        guide="finance.expense"
        title={title}
        subtitle={
          <span style={{ display: 'flex', alignItems: 'center', gap: 10 }}>
            <span
              style={{
                fontSize: 11,
                fontWeight: 600,
                padding: '3px 10px',
                borderRadius: 20,
                ...((!toReview && expenseStatusStyle[state]) || expenseStatusStyle.pending),
              }}
            >
              {toReview
                ? t('financeExpenses.register.toReview')
                : t(`financeExpenses.status.${state}`, { defaultValue: state })}
            </span>
            <span style={{ fontVariantNumeric: 'tabular-nums' }}>{amount}</span>
            <span>{formatDate(expense.expenseDate)}</span>
          </span>
        }
        breadcrumbs={[
          { label: t('financeNav.expenses'), to: '/finance/expenses' },
          { label: title },
        ]}
        actions={
          <>
            {register && canApproveExpense && expense.reviewStatus === 'rejected' && (
              <>
                <button
                  type="button"
                  style={dangerGhostBtn}
                  disabled={reviewMut.isPending}
                  onClick={() => setDeciding('write_off')}
                >
                  <Ban size={13} /> {t('financeExpenses.register.writeOff')}
                </button>
                <button
                  type="button"
                  style={primaryBtn}
                  disabled={reviewMut.isPending}
                  onClick={() => setDeciding('settle')}
                >
                  <Undo2 size={13} /> {t('financeExpenses.register.settle')}
                </button>
              </>
            )}
            {register && canApproveExpense && open && (
              <>
                <button
                  type="button"
                  style={dangerGhostBtn}
                  disabled={reviewMut.isPending}
                  onClick={() => setDeciding('reject')}
                >
                  <XCircle size={13} /> {t('financeExpenses.reject')}
                </button>
                <button
                  type="button"
                  style={ghostBtn}
                  disabled={reviewMut.isPending}
                  onClick={() => setCorrecting(true)}
                >
                  <Pencil size={13} /> {t('financeExpenses.register.correct')}
                </button>
                {toReview && !register.needsRate && (
                  <GuideBeside guide="finance.expense.confirm" className="gap-4 pe-5 min-h-11">
                    <button
                      type="button"
                      style={primaryBtn}
                      disabled={reviewMut.isPending}
                      onClick={() =>
                        reviewMut.mutate({ id: expense.id, version: expense.reviewVersion ?? 0 })
                      }
                    >
                      <CheckCircle size={13} /> {t('financeExpenses.register.confirm')}
                    </button>
                  </GuideBeside>
                )}
              </>
            )}
            {!isApproved && !fromRegister && canChangeExpense && (
              <button
                type="button"
                style={{ ...ghostBtn, color: 'var(--finance-danger)' }}
                disabled={deleteMut.isPending}
                onClick={() => setConfirmDelete(true)}
              >
                <Trash2 size={13} /> {t('financeCommon.delete')}
              </button>
            )}
            {isPending && !fromRegister && canApproveExpense && (
              <>
                <button
                  type="button"
                  style={dangerGhostBtn}
                  disabled={rejectMut.isPending || approveMut.isPending}
                  onClick={() => rejectMut.mutate(expense.id)}
                >
                  <XCircle size={13} /> {t('financeExpenses.reject')}
                </button>
                <GuideBeside guide="finance.expense.approval" className="gap-4 pe-5 min-h-11">
                  <button
                    type="button"
                    style={primaryBtn}
                    disabled={approveMut.isPending || rejectMut.isPending}
                    onClick={() => approveMut.mutate(expense.id)}
                  >
                    <CheckCircle size={13} /> {t('financeExpenses.approve')}
                  </button>
                </GuideBeside>
              </>
            )}
          </>
        }
      />

      {(isPending || fromRegister) && (
        <p
          style={{
            margin: 0,
            padding: '10px 14px',
            borderRadius: 10,
            fontSize: 13,
            color: 'var(--hub-text-muted)',
            background: isPending || toReview ? 'var(--finance-warning-soft)' : 'var(--hub-hover)',
          }}
        >
          {fromRegister
            ? registerExplainer(t, expense.reviewStatus, register)
            : t('financeExpenses.pendingExplainer')}
        </p>
      )}

      <div
        style={{
          display: 'grid',
          gridTemplateColumns: 'repeat(auto-fit, minmax(300px, 1fr))',
          gap: 20,
        }}
      >
        <div style={{ ...cardStyle, padding: 20 }}>
          <div style={{ display: 'flex', flexDirection: 'column', gap: 10 }}>
            <Field label={t('financeCommon.date')} value={formatDate(expense.expenseDate)} />
            <Field label={t('financeCommon.category')}>
              <span style={{ display: 'inline-flex', alignItems: 'center', gap: 6 }}>
                <span
                  style={{
                    width: 8,
                    height: 8,
                    borderRadius: 4,
                    background: category?.color || 'var(--finance-gray)',
                  }}
                />
                {category?.name ?? t('financeExpenses.uncategorized')}
              </span>
            </Field>
            <Field
              label={t('financeCommon.amount')}
              value={register?.needsRate ? t('financeExpenses.register.noValue') : amount}
            />
            {expense.supplierId && (
              <Field
                label={t('financeExpenses.supplier')}
                value={expense.supplierName || t('financeExpenses.supplierDeleted')}
              />
            )}
            {expense.vendor && expense.vendor !== expense.supplierName && (
              <Field label={t('financeCommon.vendor')} value={expense.vendor} />
            )}
            {expense.paymentMethod && (
              <Field
                label={t('financeExpenses.paymentMethod')}
                value={t(`financeExpenses.paymentMethods.${expense.paymentMethod}`, {
                  defaultValue: expense.paymentMethod,
                })}
              />
            )}
            {expense.notes && (
              <div
                style={{
                  marginTop: 10,
                  padding: 12,
                  background: 'var(--hub-hover)',
                  borderRadius: 8,
                  fontSize: 12,
                  color: 'var(--hub-text-muted)',
                  whiteSpace: 'pre-wrap',
                }}
              >
                {expense.notes}
              </div>
            )}
          </div>
        </div>
        <div style={{ ...cardStyle, padding: 20 }}>
          <div
            style={{
              fontSize: 11,
              color: 'var(--hub-text-dim)',
              textTransform: 'uppercase',
              letterSpacing: '0.08em',
              marginBottom: 12,
            }}
          >
            {t('financeCommon.receipt')}
            {!isApproved && !fromRegister && canChangeExpense && (
              <GuideMarker topic="finance.expense.receipt" className="ms-4 me-5" />
            )}
          </div>
          {isApproved || fromRegister || !canChangeExpense ? (
            // Locked, so the receipt can be viewed but not changed.
            receipt ? (
              <a
                href={signedApprovedReceipt.url ?? receipt}
                target="_blank"
                rel="noreferrer"
                style={{
                  display: 'inline-flex',
                  alignItems: 'center',
                  gap: 6,
                  fontSize: 13,
                  color: 'var(--finance-accent)',
                }}
              >
                <ExternalLink size={13} /> {t('financeExpenses.viewReceipt')}
              </a>
            ) : (
              <p style={{ margin: 0, fontSize: 13, color: 'var(--hub-text-muted)' }}>
                {t('financeExpenses.noReceipt')}
              </p>
            )
          ) : (
            <div aria-busy={savingReceipt}>
              <div style={{ pointerEvents: savingReceipt ? 'none' : 'auto' }}>
                <ReceiptUpload
                  value={receipt}
                  onChange={(receiptUrl) => void handleReceiptChange(receiptUrl)}
                />
              </div>
              {savingReceipt && (
                <div
                  role="status"
                  style={{ marginTop: 8, color: 'var(--hub-text-dim)', fontSize: 12 }}
                >
                  {t('financeCommon.saving')}
                </div>
              )}
            </div>
          )}
        </div>
        {register && <RegisterCard expense={expense} register={register} />}
      </div>

      {correcting && register && (
        <CorrectExpenseModal
          expense={expense}
          register={register}
          categories={categories}
          onClose={() => setCorrecting(false)}
        />
      )}

      {deciding && register && (
        <ReviewDecisionModal
          action={deciding}
          expense={expense}
          register={register}
          onClose={() => setDeciding(null)}
        />
      )}

      <ConfirmDialog
        guide="finance.expense.delete"
        open={confirmDelete}
        onClose={() => setConfirmDelete(false)}
        onConfirm={() =>
          deleteMut.mutate(expense.id, {
            onSuccess: () => {
              toast.success(t('financeExpenses.deleted'));
              void navigate({ to: '/finance/expenses' });
            },
          })
        }
        title={t('financeExpenses.deleteTitle')}
        message={t('financeExpenses.deleteConfirm', { description: title })}
        confirmLabel={t('financeCommon.delete')}
        destructive
      />
    </motion.div>
  );
};

const dangerGhostBtn: React.CSSProperties = {
  ...ghostBtn,
  color: 'var(--finance-error)',
  borderColor: 'color-mix(in srgb, var(--finance-error) 30%, transparent)',
};

/** What each finished or rejected review means for the money and the reports. */
const DECIDED: Record<string, string> = {
  rejected: 'rejected',
  settled: 'settled',
  written_off: 'writtenOff',
  voided: 'voided',
};

/** The built-in reasons an entry is undone or rejected for at the till. Any other is in words. */
const UNDO_REASONS = [
  'entered_by_mistake',
  'duplicate_entry',
  'wrong_amount',
  'wrong_item',
  'other',
];

/** Why it was reviewed. The till has a list to pick from; what someone typed stays as written. */
function reviewReason(
  t: TFunction<'financeCommon'>,
  reviewStatus: string | null | undefined,
  reason: string
): string {
  if (reviewStatus !== 'voided' && reviewStatus !== 'rejected') return reason;
  const { reason: code, note } = splitRejection(reason);
  if (!UNDO_REASONS.includes(code)) return reason;
  const named = t(`financeExpenses.register.undoReasons.${code}`);
  return note ? `${named}: ${note}` : named;
}

/** Where a till expense stands, and why it has no other buttons. */
function registerExplainer(
  t: TFunction<'financeCommon'>,
  reviewStatus: string | null | undefined,
  register: RegisterDetails | undefined
): string {
  const state =
    reviewStatus === 'pending'
      ? register?.needsRate
        ? 'needsRate'
        : 'toReview'
      : (DECIDED[reviewStatus ?? ''] ?? 'reviewed');
  return `${t(`financeExpenses.register.explain.${state}`)} ${t('financeExpenses.register.explain.locked')}`;
}

/** What happened at the till, as the cashier recorded it, and who reviewed it. */
const RegisterCard: React.FC<{ expense: ExpenseData; register: RegisterDetails }> = ({
  expense,
  register,
}) => {
  const { t } = useTranslation('financeCommon');
  const paidCurrency = expense.originalCurrency || register.baseCurrency;
  return (
    <section
      aria-label={t('financeExpenses.register.title')}
      style={{ ...cardStyle, padding: 20, display: 'flex', flexDirection: 'column', gap: 10 }}
    >
      <h3 style={{ margin: 0, fontSize: 14, fontWeight: 600, color: 'var(--hub-text)' }}>
        {t('financeExpenses.register.title')}
      </h3>
      <Field
        label={t('financeExpenses.register.cashier')}
        value={register.cashierName || t('financeExpenses.register.unknown')}
      />
      <Field
        label={t('financeExpenses.register.location')}
        value={register.locationName || t('financeExpenses.register.unknown')}
      />
      <Field
        label={t('financeExpenses.register.paid')}
        value={formatExact(expense.originalAmount ?? expense.amount, paidCurrency)}
      />
      {expense.originalCurrency && (
        <Field
          label={t('financeExpenses.register.rateLabel', {
            base: register.baseCurrency,
            currency: expense.originalCurrency,
          })}
          value={expense.exchangeRate || t('financeExpenses.register.noRate')}
        />
      )}
      {expense.reference && (
        <Field label={t('financeExpenses.register.receiptNumber')} value={expense.reference} />
      )}
      {register.reviewedAt && (
        <Field
          label={t('financeExpenses.register.reviewedBy')}
          value={[register.reviewedByName, formatDate(register.reviewedAt)]
            .filter(Boolean)
            .join(' · ')}
        />
      )}
      {register.reviewReason && (
        <Field
          label={t('financeExpenses.register.reviewReason')}
          value={reviewReason(t, expense.reviewStatus, register.reviewReason)}
        />
      )}
    </section>
  );
};

const Field: React.FC<{ label: string; value?: string; children?: React.ReactNode }> = ({
  label,
  value,
  children,
}) => (
  <div
    style={{
      display: 'flex',
      justifyContent: 'space-between',
      gap: 12,
      padding: '6px 0',
      borderBottom: '1px solid var(--hub-border)',
    }}
  >
    <span style={{ fontSize: 12, color: 'var(--hub-text-muted)' }}>{label}</span>
    <span
      style={{
        fontSize: 13,
        color: 'var(--hub-text)',
        fontWeight: 600,
        textAlign: 'end',
        overflowWrap: 'anywhere',
      }}
    >
      {value ?? children}
    </span>
  </div>
);

export default ExpenseDetail;
