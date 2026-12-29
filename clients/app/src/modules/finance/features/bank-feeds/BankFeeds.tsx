import { GuideBeside } from '../../../../shared/components/GuideBeside';
import { GuideMarker } from '@voxire/guide';
import React, { useState } from 'react';
import { useTranslation } from 'react-i18next';
import { pageTitle } from '../../shared/lib/pageTitle';
import { HelmetContainer } from '@voxire/components';
import { getOneKitErrorMessage } from '@voxire/api';
import { motion } from 'motion/react';
import {
  CheckCircle,
  Link as LinkIcon,
  Building2,
  CreditCard,
  PiggyBank,
  Wallet,
} from 'lucide-react';
import PageHeader from '../../shared/components/PageHeader';
import MoneyDisplay from '../../shared/components/MoneyDisplay';
import Modal from '../../shared/components/Modal';
import { SkeletonRow } from '../../shared/components/Skeleton';
import LoadError from '../../shared/components/LoadError';
import {
  useBankAccounts,
  useBankTransactions,
  useCreateBankAccount,
} from '../../shared/hooks/useBankAccounts';
import {
  cardStyle,
  ghostBtn,
  inputStyle,
  labelStyle,
  primaryBtn,
  ACCENT,
} from '../../shared/lib/tokens';
import { canFinancePermission } from '../../shared/lib/financePermissions';

// The stored value is the account type; only its label is translated.
const ACCOUNT_TYPES = ['checking', 'savings', 'credit', 'cash', 'other'] as const;

const iconFor: Record<
  string,
  React.ComponentType<{ size?: number; style?: React.CSSProperties }>
> = {
  checking: Building2,
  savings: PiggyBank,
  credit: CreditCard,
  cash: Wallet,
  other: Building2,
};

const BankFeeds: React.FC = () => {
  const { t } = useTranslation('financeCommon');
  const accountsQuery = useBankAccounts();
  const {
    data: accounts = [],
    isLoading,
    isError: accountsError,
    isFetching: accountsFetching,
    refetch: refetchAccounts,
  } = accountsQuery;
  const createAccount = useCreateBankAccount();
  const [selected, setSelected] = useState<string | undefined>();
  const [showConnect, setShowConnect] = useState(false);
  const [submitError, setSubmitError] = useState<string | null>(null);
  const [form, setForm] = useState({
    name: '',
    bankName: '',
    accountType: 'checking',
    lastFour: '',
    balance: '0',
    currency: 'USD',
  });
  const {
    data: transactions = [],
    isLoading: transactionsLoading,
    isError: transactionsError,
    refetch: refetchTransactions,
  } = useBankTransactions(selected);
  const canManageAccounts = canFinancePermission('finance:bank_feeds:manage');

  const total = accounts.reduce((s: number, a) => s + (a.balance ?? 0), 0);

  const openConnectModal = (): void => {
    setSubmitError(null);
    setShowConnect(true);
  };

  const closeConnectModal = (): void => {
    setSubmitError(null);
    setShowConnect(false);
  };

  const updateForm = (patch: Partial<typeof form>): void => {
    setSubmitError(null);
    setForm((current) => ({ ...current, ...patch }));
  };

  const handleCreateAccount = (): void => {
    if (!canManageAccounts || createAccount.isPending) return;
    const trimmedName = form.name.trim();
    const trimmedBank = form.bankName.trim();
    const trimmedLastFour = form.lastFour.trim();
    const trimmedBalance = form.balance.trim();
    const trimmedCurrency = (form.currency.trim() || 'USD').toUpperCase();

    if (!trimmedName) {
      setSubmitError(t('financeBankAccounts.validation.nameRequired'));
      return;
    }
    if (trimmedLastFour && !/^\d{4}$/.test(trimmedLastFour)) {
      setSubmitError(t('financeBankAccounts.validation.last4Invalid'));
      return;
    }
    const parsedBalance = trimmedBalance === '' ? 0 : Number(trimmedBalance);
    if (!Number.isFinite(parsedBalance) || parsedBalance < 0) {
      setSubmitError(t('financeBankAccounts.validation.balanceInvalid'));
      return;
    }
    if (!/^[A-Z]{3}$/.test(trimmedCurrency)) {
      setSubmitError(t('financeBankAccounts.validation.currencyInvalid'));
      return;
    }

    setSubmitError(null);
    createAccount.mutate(
      {
        name: trimmedName,
        bankName: trimmedBank,
        accountType: form.accountType,
        lastFour: trimmedLastFour,
        balance: parsedBalance,
        currency: trimmedCurrency,
      },
      {
        onSuccess: () => {
          setSubmitError(null);
          setShowConnect(false);
          setForm({
            name: '',
            bankName: '',
            accountType: 'checking',
            lastFour: '',
            balance: '0',
            currency: 'USD',
          });
        },
        onError: (error) => {
          setSubmitError(getOneKitErrorMessage(error, t('financeErrors.generic')));
        },
      }
    );
  };

  return (
    <motion.div
      initial={{ opacity: 0, y: 4 }}
      animate={{ opacity: 1, y: 0 }}
      style={{ display: 'flex', flexDirection: 'column', gap: 20 }}
    >
      <HelmetContainer title={pageTitle(t('financeCommon.pageTitles.bankFeeds'))} />
      <PageHeader
        guide="finance.bank"
        title={t('financeBankAccounts.title')}
        subtitle={
          // Nothing is claimed until the list has loaded: while the request
          // was retrying, "0 connected accounts" read as a real answer.
          isLoading || accountsError ? undefined : (
            <>
              {t('financeBankAccounts.accountCount', { count: accounts.length })} &middot;{' '}
              <MoneyDisplay amount={total} /> {t('financeBankAccounts.totalBalance')}
              <GuideMarker topic="finance.bank.total" className="ms-4 me-5 my-3.5 align-middle" />
            </>
          )
        }
        actions={
          canManageAccounts ? (
            <button type="button" style={primaryBtn} onClick={openConnectModal}>
              <LinkIcon size={13} /> {t('financeBankAccounts.connect')}
            </button>
          ) : undefined
        }
      />

      {isLoading ? (
        <div style={{ ...cardStyle, padding: 20 }}>
          <SkeletonRow />
        </div>
      ) : accountsError ? (
        <LoadError
          title={t('financeBankAccounts.loadFailedTitle')}
          message={t('financeBankAccounts.loadFailed')}
          retrying={accountsFetching}
          onRetry={() => void refetchAccounts()}
        />
      ) : accounts.length === 0 ? (
        <div
          style={{ ...cardStyle, padding: 24, display: 'flex', flexDirection: 'column', gap: 12 }}
        >
          <h3 style={{ margin: 0, fontSize: 15, fontWeight: 600, color: 'var(--hub-text)' }}>
            {t('financeBankAccounts.emptyTitle')}
          </h3>
          <p style={{ margin: 0, fontSize: 13, color: 'var(--hub-text-muted)', lineHeight: 1.5 }}>
            {t('financeBankAccounts.emptyDescription')}
          </p>
          {canManageAccounts && (
            <button
              type="button"
              style={{ ...primaryBtn, alignSelf: 'flex-start' }}
              onClick={openConnectModal}
            >
              <LinkIcon size={13} /> {t('financeBankAccounts.connect')}
            </button>
          )}
        </div>
      ) : (
        <>
          <div
            style={{
              display: 'grid',
              gridTemplateColumns: 'repeat(auto-fill, minmax(260px, 1fr))',
              gap: 14,
            }}
          >
            {accounts.map((a) => {
              const Icon = iconFor[a.type ?? ''] ?? Building2;
              return (
                <button
                  type="button"
                  key={a.id}
                  onClick={() => setSelected(selected === a.id ? undefined : a.id)}
                  style={{
                    ...cardStyle,
                    padding: 16,
                    textAlign: 'start',
                    cursor: 'pointer',
                    borderColor: selected === a.id ? ACCENT : 'var(--hub-border)',
                  }}
                >
                  <div
                    style={{
                      display: 'flex',
                      alignItems: 'center',
                      justifyContent: 'space-between',
                      marginBottom: 10,
                    }}
                  >
                    <span
                      style={{
                        display: 'flex',
                        alignItems: 'center',
                        justifyContent: 'center',
                        width: 36,
                        height: 36,
                        borderRadius: 10,
                        background: 'var(--finance-accent-soft)',
                        color: ACCENT,
                      }}
                    >
                      <Icon size={16} />
                    </span>
                    <span
                      style={{
                        fontSize: 11,
                        color: 'var(--hub-text-dim)',
                        textTransform: 'uppercase',
                      }}
                    >
                      {a.type}
                    </span>
                  </div>
                  <div style={{ fontSize: 13, fontWeight: 600, color: 'var(--hub-text)' }}>
                    {a.institution || a.name}
                    {a.mask ? <> &middot;&middot;&middot;&middot; {a.mask}</> : null}
                  </div>
                  <div
                    style={{
                      fontSize: 20,
                      fontWeight: 700,
                      color: (a.balance ?? 0) < 0 ? 'var(--finance-danger)' : 'var(--hub-text)',
                      marginTop: 6,
                    }}
                  >
                    <MoneyDisplay amount={a.balance} currency={a.currency || undefined} />
                  </div>
                </button>
              );
            })}
          </div>

          <div style={{ ...cardStyle, overflow: 'hidden' }}>
            <div
              style={{
                padding: '14px 16px',
                borderBottom: '1px solid var(--hub-border)',
                fontSize: 12,
                color: 'var(--hub-text-muted)',
              }}
            >
              {selected ? 'Account transactions' : 'All recent transactions'}
            </div>
            {transactionsLoading ? (
              <div style={{ padding: 16 }}>
                <SkeletonRow count={3} />
              </div>
            ) : transactionsError ? (
              <div role="alert" style={{ padding: 16 }}>
                <p style={{ margin: '0 0 12px', fontSize: 13, color: 'var(--hub-text)' }}>
                  {t('financeErrors.generic')}
                </p>
                <button type="button" style={ghostBtn} onClick={() => void refetchTransactions()}>
                  {t('financeCommon.refresh')}
                </button>
              </div>
            ) : transactions.length === 0 ? (
              <div
                style={{
                  padding: 20,
                  textAlign: 'center',
                  color: 'var(--hub-text-dim)',
                  fontSize: 13,
                }}
              >
                {t('financeCommon.noData')}
              </div>
            ) : (
              <table style={{ width: '100%', borderCollapse: 'collapse' }}>
                <thead>
                  <tr style={{ borderBottom: '1px solid var(--hub-border)' }}>
                    {['Date', 'Description', 'Category', 'Amount', 'Match'].map((h) => (
                      <th
                        key={h}
                        style={{
                          padding: '10px 16px',
                          textAlign: h === 'Amount' ? 'end' : 'start',
                          fontSize: 11,
                          fontWeight: 600,
                          textTransform: 'uppercase',
                          letterSpacing: '0.07em',
                          color: 'var(--hub-text-dim)',
                        }}
                      >
                        {h}
                      </th>
                    ))}
                  </tr>
                </thead>
                <tbody>
                  {transactions.map((t) => (
                    <tr key={t.id} style={{ borderBottom: '1px solid var(--hub-border)' }}>
                      <td
                        style={{
                          padding: '10px 16px',
                          fontSize: 12,
                          color: 'var(--hub-text-muted)',
                        }}
                      >
                        {t.date}
                      </td>
                      <td style={{ padding: '10px 16px', fontSize: 13, color: 'var(--hub-text)' }}>
                        {t.description}
                      </td>
                      <td
                        style={{
                          padding: '10px 16px',
                          fontSize: 12,
                          color: 'var(--hub-text-muted)',
                        }}
                      >
                        {t.category}
                      </td>
                      <td
                        style={{
                          padding: '10px 16px',
                          fontSize: 13,
                          fontWeight: 600,
                          textAlign: 'end',
                          color:
                            (t.amount ?? 0) >= 0 ? 'var(--finance-success)' : 'var(--hub-text)',
                        }}
                      >
                        <MoneyDisplay
                          amount={t.amount ?? 0}
                          currency={t.currency || undefined}
                          signed
                        />
                      </td>
                      <td style={{ padding: '10px 16px', fontSize: 11 }}>
                        <span
                          style={{
                            padding: '2px 8px',
                            borderRadius: 20,
                            background: t.matched
                              ? 'var(--finance-success-soft)'
                              : 'var(--finance-warning-soft)',
                            color: t.matched ? 'var(--finance-success)' : 'var(--finance-warning)',
                            fontWeight: 600,
                          }}
                        >
                          {t.matched ? 'Matched' : 'Pending'}
                        </span>
                      </td>
                    </tr>
                  ))}
                </tbody>
              </table>
            )}
          </div>
        </>
      )}

      <Modal
        guide="finance.bank.connect"
        open={showConnect && canManageAccounts}
        onClose={closeConnectModal}
        title={t('financeBankAccounts.addAccount')}
        footer={
          <>
            <button
              type="button"
              style={ghostBtn}
              onClick={closeConnectModal}
              disabled={createAccount.isPending}
            >
              {t('financeCommon.cancel')}
            </button>
            <button
              type="button"
              style={{
                ...primaryBtn,
                opacity: createAccount.isPending ? 0.6 : 1,
                cursor: createAccount.isPending ? 'not-allowed' : 'pointer',
              }}
              onClick={handleCreateAccount}
              disabled={createAccount.isPending}
            >
              <CheckCircle size={13} />
              {createAccount.isPending
                ? t('financeBankAccounts.adding')
                : t('financeBankAccounts.addAccountAction')}
            </button>
          </>
        }
      >
        <div style={{ display: 'flex', flexDirection: 'column', gap: 12 }}>
          {submitError && (
            <div
              role="alert"
              style={{
                padding: '10px 12px',
                borderRadius: 8,
                background: 'var(--finance-danger-soft, rgba(220, 38, 38, 0.1))',
                color: 'var(--finance-danger, #dc2626)',
                fontSize: 13,
                lineHeight: 1.4,
              }}
            >
              {submitError}
            </div>
          )}
          <div style={{ display: 'flex', flexDirection: 'column', gap: 6 }}>
            <label style={labelStyle} htmlFor="bank-account-name">
              {t('financeBankAccounts.accountName')}
            </label>
            <input
              id="bank-account-name"
              autoFocus
              value={form.name}
              onChange={(event) => updateForm({ name: event.target.value })}
              placeholder={t('financeBankAccounts.namePlaceholder')}
              style={inputStyle}
            />
          </div>
          <div style={{ display: 'flex', flexDirection: 'column', gap: 6 }}>
            <label style={labelStyle} htmlFor="bank-account-bank">
              {t('financeBankAccounts.bank')}
            </label>
            <input
              id="bank-account-bank"
              value={form.bankName}
              onChange={(event) => updateForm({ bankName: event.target.value })}
              placeholder={t('financeBankAccounts.bankOptionalPlaceholder')}
              style={inputStyle}
            />
          </div>
          <div style={{ display: 'grid', gridTemplateColumns: '1fr 1fr', gap: 12 }}>
            <div style={{ display: 'flex', flexDirection: 'column', gap: 6 }}>
              <label style={labelStyle} htmlFor="bank-account-type">
                {t('financeBankAccounts.typeLabel')}
              </label>
              <select
                id="bank-account-type"
                value={form.accountType}
                onChange={(event) => updateForm({ accountType: event.target.value })}
                style={inputStyle}
              >
                {ACCOUNT_TYPES.map((type) => (
                  <option key={type} value={type}>
                    {t(`financeBankAccounts.type.${type}`)}
                  </option>
                ))}
              </select>
            </div>
            <div style={{ display: 'flex', flexDirection: 'column', gap: 6 }}>
              <label style={labelStyle} htmlFor="bank-account-last-four">
                {t('financeBankAccounts.last4')}
              </label>
              <input
                id="bank-account-last-four"
                inputMode="numeric"
                maxLength={4}
                value={form.lastFour}
                onChange={(event) =>
                  updateForm({
                    lastFour: event.target.value.replace(/\D/g, '').slice(0, 4),
                  })
                }
                placeholder={t('financeBankAccounts.last4OptionalPlaceholder')}
                style={inputStyle}
              />
            </div>
          </div>
          <div style={{ display: 'grid', gridTemplateColumns: '1fr 1fr', gap: 12 }}>
            <div style={{ display: 'flex', flexDirection: 'column', gap: 6 }}>
              <GuideBeside guide="finance.bank.balance" className="gap-4 pe-5 min-h-11">
                <label style={labelStyle} htmlFor="bank-account-balance">
                  {t('financeBankAccounts.openingBalance')}
                </label>
              </GuideBeside>
              <input
                id="bank-account-balance"
                type="number"
                min="0"
                step="any"
                value={form.balance}
                onChange={(event) => updateForm({ balance: event.target.value })}
                style={inputStyle}
              />
            </div>
            <div style={{ display: 'flex', flexDirection: 'column', gap: 6 }}>
              <label style={labelStyle} htmlFor="bank-account-currency">
                {t('financeBankAccounts.currency')}
              </label>
              <input
                id="bank-account-currency"
                maxLength={3}
                value={form.currency}
                onChange={(event) => updateForm({ currency: event.target.value })}
                style={inputStyle}
              />
            </div>
          </div>
          <p style={{ margin: 0, fontSize: 12, color: 'var(--hub-text-dim)' }}>
            {t('financeBankAccounts.manualTrackingNote')}
          </p>
        </div>
      </Modal>
    </motion.div>
  );
};

export default BankFeeds;
