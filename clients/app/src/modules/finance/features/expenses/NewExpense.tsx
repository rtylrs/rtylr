import { GuideBeside } from '../../../../shared/components/GuideBeside';
import React, { useState } from 'react';
import { useTranslation } from 'react-i18next';
import { pageTitle } from '../../shared/lib/pageTitle';
import { HelmetContainer } from '@voxire/components';
import { useNavigate } from '@tanstack/react-router';
import { motion } from 'motion/react';
import { Save, ArrowLeft } from 'lucide-react';
import { toast } from 'sonner';
import PageHeader from '../../shared/components/PageHeader';
import ReceiptUpload from '../../shared/components/ReceiptUpload';
import CurrencyInput from '../../shared/components/CurrencyInput';
import { minorToMajor } from '../../shared/lib/money';
import { useSettings } from '../../shared/lib/settings';
import { useFinanceSettingsReady } from '../../shared/lib/financeSettingsReady';
import { useExpenseCategories } from '../../shared/hooks/useExpenseCategories';
import { useCreateExpense } from './useExpenses';
import { useErpSuppliers } from '../../shared/hooks/queries/useErpSuppliers';
import { cardStyle, ghostBtn, primaryBtn, inputStyle, labelStyle } from '../../shared/lib/tokens';
import { todayIso } from '../../shared/lib/date';
import { PAYMENT_METHODS, lastPaymentMethod, rememberPaymentMethod } from './expenseDisplay';

const NewExpense: React.FC = () => {
  const { t } = useTranslation('financeCommon');
  const navigate = useNavigate();
  const currency = useSettings((state) => state.currency);
  const settingsReady = useFinanceSettingsReady();
  const { data: categories = [] } = useExpenseCategories();
  const [receipt, setReceipt] = useState<string | null>(null);
  const [description, setDescription] = useState('');
  const [amount, setAmount] = useState(0);
  const [categoryId, setCategoryId] = useState<number | undefined>(undefined);
  const [date, setDate] = useState(todayIso());
  const [notes, setNotes] = useState('');
  const [vendor, setVendor] = useState('');
  const [paymentMethod, setPaymentMethod] = useState(lastPaymentMethod);
  const [supplierId, setSupplierId] = useState('');
  const { data: suppliers, isLoading: suppliersLoading } = useErpSuppliers();
  const supplier = suppliers?.find((s) => s.id === supplierId);
  const createExpense = useCreateExpense();

  const handleSave = (): void => {
    if (!settingsReady) return;
    if (!description.trim()) {
      toast.error(t('financeExpenses.register.descriptionRequired'));
      return;
    }
    const amountInMajorUnits = minorToMajor(amount, currency);
    if (!Number.isFinite(amountInMajorUnits) || amountInMajorUnits <= 0) {
      toast.error(t('financeExpenses.amountPositive'));
      return;
    }
    createExpense.mutate(
      {
        description,
        amount: amountInMajorUnits,
        categoryId,
        currency,
        expenseDate: date,
        receiptUrl: receipt ?? undefined,
        notes,
        // The name is kept with the expense, so search and exports still read it.
        vendor: supplier ? supplier.name : vendor.trim(),
        supplierId: supplier?.id,
        paymentMethod,
      },
      {
        onSuccess: () => {
          rememberPaymentMethod(paymentMethod);
          toast.success(t('financeExpenses.submitted'));
          navigate({ to: '/finance/expenses' });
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
      <HelmetContainer title={pageTitle(t('financeCommon.pageTitles.submitExpense'))} />
      <PageHeader
        guide="finance.new-expense"
        title={t('financeExpenses.submitTitle')}
        breadcrumbs={[
          { label: t('financeNav.expenses'), to: '/finance/expenses' },
          { label: t('financeCommon.new') },
        ]}
      />

      <div
        style={{
          display: 'grid',
          gridTemplateColumns: 'repeat(auto-fit, minmax(min(100%, 320px), 1fr))',
          gap: 20,
        }}
      >
        <div
          style={{ ...cardStyle, padding: 20, display: 'flex', flexDirection: 'column', gap: 14 }}
        >
          <div>
            <label style={labelStyle}>{t('financeExpenses.description')}</label>
            <input
              value={description}
              onChange={(e) => setDescription(e.target.value)}
              style={{ ...inputStyle, marginTop: 6 }}
              placeholder={t('financeExpenses.descriptionPlaceholder')}
            />
          </div>
          <div
            style={{
              display: 'grid',
              gridTemplateColumns: 'repeat(auto-fit, minmax(min(100%, 200px), 1fr))',
              gap: 12,
            }}
          >
            <div>
              <label style={labelStyle}>{t('financeExpenses.amount')}</label>
              <div style={{ marginTop: 6 }}>
                <CurrencyInput value={amount} onChange={setAmount} currency={currency} />
              </div>
            </div>
            <div>
              <label style={labelStyle}>{t('financeExpenses.date')}</label>
              <input
                type="date"
                value={date}
                onChange={(e) => setDate(e.target.value)}
                style={{ ...inputStyle, marginTop: 6 }}
              />
            </div>
          </div>
          <div>
            <label style={labelStyle} htmlFor="expense-category">
              {t('financeExpenses.category')}
            </label>
            <select
              id="expense-category"
              value={categoryId ?? ''}
              onChange={(e) =>
                setCategoryId(e.target.value === '' ? undefined : Number(e.target.value))
              }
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
            <GuideBeside guide="finance.new-expense.supplier" className="gap-4 pe-5 min-h-11">
              <label style={labelStyle} htmlFor="expense-supplier">
                {t('financeExpenses.supplier')}
              </label>
            </GuideBeside>
            {suppliers === null || suppliers?.length === 0 ? (
              <p
                id="expense-supplier"
                style={{ margin: '6px 0 0', fontSize: 12, color: 'var(--hub-text-dim)' }}
              >
                {t(
                  suppliers === null
                    ? 'financeExpenses.supplierUnavailable'
                    : 'financeExpenses.supplierNone'
                )}
              </p>
            ) : (
              <select
                id="expense-supplier"
                value={supplierId}
                onChange={(e) => setSupplierId(e.target.value)}
                disabled={suppliersLoading}
                style={{ ...inputStyle, marginTop: 6 }}
              >
                <option value="">{t('financeExpenses.noSupplier')}</option>
                {(suppliers ?? []).map((s) => (
                  <option key={s.id} value={s.id}>
                    {s.name}
                  </option>
                ))}
              </select>
            )}
          </div>
          <div style={{ display: 'grid', gridTemplateColumns: '1fr 1fr', gap: 12 }}>
            {!supplier && (
              <div>
                <label style={labelStyle} htmlFor="expense-vendor">
                  {t('financeExpenses.vendor')}
                </label>
                <input
                  id="expense-vendor"
                  value={vendor}
                  onChange={(e) => setVendor(e.target.value)}
                  style={{ ...inputStyle, marginTop: 6 }}
                  placeholder={t('financeExpenses.vendorPlaceholder')}
                />
              </div>
            )}
            <div>
              <label style={labelStyle} htmlFor="expense-payment-method">
                {t('financeExpenses.paymentMethod')}
              </label>
              <select
                id="expense-payment-method"
                value={paymentMethod}
                onChange={(e) => setPaymentMethod(e.target.value)}
                style={{ ...inputStyle, marginTop: 6 }}
              >
                {PAYMENT_METHODS.map((method) => (
                  <option key={method} value={method}>
                    {t(`financeExpenses.paymentMethods.${method}`)}
                  </option>
                ))}
              </select>
            </div>
          </div>
          <div>
            <label style={labelStyle}>{t('financeExpenses.notes')}</label>
            <textarea
              value={notes}
              onChange={(e) => setNotes(e.target.value)}
              rows={3}
              style={{ ...inputStyle, marginTop: 6, resize: 'vertical', fontFamily: 'inherit' }}
            />
          </div>
        </div>
        <div style={{ ...cardStyle, padding: 20 }}>
          <GuideBeside guide="finance.new-expense.receipt" className="gap-4 pe-5 min-h-11">
            <div
              style={{
                fontSize: 11,
                color: 'var(--hub-text-dim)',
                textTransform: 'uppercase',
                letterSpacing: '0.08em',
                marginBottom: 12,
              }}
            >
              {t('financeExpenses.receipt')}
            </div>
          </GuideBeside>
          <ReceiptUpload value={receipt} onChange={setReceipt} />
        </div>
      </div>

      <div style={{ display: 'flex', justifyContent: 'space-between' }}>
        <button
          type="button"
          style={ghostBtn}
          onClick={() => navigate({ to: '/finance/expenses' })}
          disabled={createExpense.isPending}
        >
          <ArrowLeft size={13} /> {t('financeCommon.cancel')}
        </button>
        <GuideBeside guide="finance.new-expense.submit" className="gap-4 pe-5 min-h-11">
          <button
            type="button"
            style={{ ...primaryBtn, opacity: createExpense.isPending || !settingsReady ? 0.6 : 1 }}
            onClick={handleSave}
            disabled={createExpense.isPending || !settingsReady}
          >
            <Save size={13} />{' '}
            {createExpense.isPending
              ? t('financeExpenses.submitting')
              : t('financeExpenses.submit')}
          </button>
        </GuideBeside>
      </div>
    </motion.div>
  );
};

export default NewExpense;
