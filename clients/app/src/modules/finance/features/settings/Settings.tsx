import { GuideBeside } from '../../../../shared/components/GuideBeside';
import { GuideMarker } from '@voxire/guide';
import React, { useEffect, useId, useState } from 'react';
import { Link } from '@tanstack/react-router';
import { useTranslation } from 'react-i18next';
import { Save } from 'lucide-react';
import { toast } from 'sonner';
import LoadError from '../../shared/components/LoadError';
import {
  FINANCE_SETTINGS_FIELDS,
  invalidFinanceSettingsFields,
  useSaveFinanceSettings,
  useSyncedFinanceSettings,
  type FinanceSettingsData,
  type FinanceSettingsInput,
} from '../../shared/hooks/useFinanceSettings';
import { canFinancePermission } from '../../shared/lib/financePermissions';
import { cardStyle, inputStyle, labelStyle, primaryBtn } from '../../shared/lib/tokens';

function editable(settings: FinanceSettingsData): FinanceSettingsInput {
  return {
    companyName: settings.companyName,
    companyEmail: settings.companyEmail,
    brandColor: settings.brandColor,
    invoicePrefix: settings.invoicePrefix,
    invoiceNotes: settings.invoiceNotes,
  };
}

const FinanceSettings: React.FC = () => {
  const { t, i18n } = useTranslation('financeCommon');
  const canManage = canFinancePermission('finance:settings:manage');
  const canManageTax = canFinancePermission('finance:tax:configure');
  const { data, isError, isFetching, refetch } = useSyncedFinanceSettings();
  const save = useSaveFinanceSettings();
  const [draft, setDraft] = useState<FinanceSettingsInput | null>(null);
  const [saveFailed, setSaveFailed] = useState(false);
  const id = useId();

  useEffect(() => {
    if (data) setDraft(editable(data));
  }, [data]);

  if (!data) {
    if (isError) {
      return (
        <LoadError
          title={t('financeSettings.loadFailed')}
          message={t('financeSettings.loadFailedMessage')}
          onRetry={() => void refetch()}
          retrying={isFetching}
        />
      );
    }
    return (
      <p role="status" className="p-5 text-sm" style={{ color: 'var(--hub-text-muted)' }}>
        {t('financeSettings.loading')}
      </p>
    );
  }

  const form = draft ?? editable(data);
  const invalid = canManage
    ? invalidFinanceSettingsFields(form)
    : new Set<keyof FinanceSettingsInput>();
  const changed = FINANCE_SETTINGS_FIELDS.some((field) => form[field] !== data[field]);
  const blocked = !changed || invalid.size > 0 || save.isPending;
  const set = (field: keyof FinanceSettingsInput, value: string): void => {
    setSaveFailed(false);
    setDraft({ ...form, [field]: value });
  };
  const submit = (event: React.FormEvent): void => {
    event.preventDefault();
    if (!canManage || blocked) return;
    save.mutate(form, {
      onSuccess: () => toast.success(t('financeSettings.saved')),
      onError: () => setSaveFailed(true),
    });
  };
  const fieldId = (field: string) => `${id}-${field}`;
  const errorFor = (field: keyof FinanceSettingsInput, message: string) =>
    invalid.has(field) ? (
      <p
        id={`${fieldId(field)}-error`}
        className="text-xs"
        style={{ color: 'var(--finance-danger)' }}
      >
        {message}
      </p>
    ) : null;
  const describedBy = (field: keyof FinanceSettingsInput) =>
    invalid.has(field) ? `${fieldId(field)}-error` : undefined;
  const taxRate = new Intl.NumberFormat(i18n.language, { maximumFractionDigits: 2 }).format(
    data.defaultTaxRate
  );

  return (
    <form className="w-full min-w-0 space-y-5" onSubmit={submit} noValidate>
      <div className="flex flex-col gap-3 sm:flex-row sm:items-center sm:justify-between">
        <GuideBeside guide="finance.settings" className="gap-4 pe-5 min-h-11">
          <p className="text-sm" style={{ color: 'var(--hub-text-muted)' }}>
            {canManage ? t('financeSettings.sharedNote') : t('financeSettings.readOnly')}
          </p>
        </GuideBeside>
        {canManage && (
          <button
            type="submit"
            style={{
              ...primaryBtn,
              justifyContent: 'center',
              opacity: blocked ? 0.5 : 1,
              cursor: blocked ? 'not-allowed' : 'pointer',
            }}
            disabled={blocked}
          >
            <Save size={13} />
            {save.isPending ? t('financeSettings.saving') : t('financeSettings.save')}
          </button>
        )}
      </div>

      {saveFailed && (
        <p role="alert" className="text-sm" style={{ color: 'var(--finance-danger)' }}>
          {t('financeSettings.saveFailed')}
        </p>
      )}

      <div className="grid grid-cols-1 gap-5 lg:grid-cols-2">
        <Card
          title={
            <>
              {t('financeSettings.company.heading')}
              {canManage && <GuideMarker topic="finance.settings.identity" className="ms-4 me-5" />}
            </>
          }
        >
          <Field id={fieldId('companyName')} label={t('financeSettings.company.name')}>
            <input
              id={fieldId('companyName')}
              value={form.companyName}
              maxLength={255}
              disabled={!canManage}
              onChange={(e) => set('companyName', e.target.value)}
              style={inputStyle}
            />
          </Field>
          <Field id={fieldId('companyEmail')} label={t('financeSettings.company.billingEmail')}>
            <input
              id={fieldId('companyEmail')}
              type="email"
              dir="ltr"
              value={form.companyEmail}
              maxLength={255}
              disabled={!canManage}
              aria-invalid={invalid.has('companyEmail')}
              aria-describedby={describedBy('companyEmail')}
              onChange={(e) => set('companyEmail', e.target.value)}
              style={inputStyle}
            />
            {errorFor('companyEmail', t('financeSettings.errors.email'))}
          </Field>
          <Field id={fieldId('brandColor')} label={t('financeSettings.company.brandColor')}>
            <div className="flex items-center gap-2">
              <input
                type="color"
                aria-label={t('financeSettings.company.brandColorPicker')}
                value={invalid.has('brandColor') ? '#000000' : form.brandColor}
                disabled={!canManage}
                onChange={(e) => set('brandColor', e.target.value)}
                className="h-9 w-11 shrink-0 rounded-lg border-0 bg-transparent"
              />
              <input
                id={fieldId('brandColor')}
                dir="ltr"
                value={form.brandColor}
                maxLength={7}
                disabled={!canManage}
                aria-invalid={invalid.has('brandColor')}
                aria-describedby={describedBy('brandColor')}
                onChange={(e) => set('brandColor', e.target.value)}
                style={inputStyle}
              />
            </div>
            {errorFor('brandColor', t('financeSettings.errors.color'))}
          </Field>
        </Card>

        <Card
          title={
            <>
              {t('financeSettings.invoicing.heading')}
              {canManage && <GuideMarker topic="finance.settings.prefix" className="ms-4 me-5" />}
            </>
          }
        >
          <Field id={fieldId('invoicePrefix')} label={t('financeSettings.invoicing.prefix')}>
            <input
              id={fieldId('invoicePrefix')}
              dir="ltr"
              value={form.invoicePrefix}
              maxLength={16}
              disabled={!canManage}
              aria-invalid={invalid.has('invoicePrefix')}
              aria-describedby={[`${fieldId('invoicePrefix')}-hint`, describedBy('invoicePrefix')]
                .filter(Boolean)
                .join(' ')}
              onChange={(e) => set('invoicePrefix', e.target.value)}
              style={inputStyle}
            />
            <p
              id={`${fieldId('invoicePrefix')}-hint`}
              className="text-xs"
              style={{ color: 'var(--hub-text-muted)' }}
            >
              {t('financeSettings.invoicing.prefixHint', {
                example: `${form.invoicePrefix.trim() || 'INV'}-${new Date().getFullYear()}-0001`,
              })}
            </p>
            {errorFor('invoicePrefix', t('financeSettings.errors.prefix'))}
          </Field>
          <Field id={fieldId('invoiceNotes')} label={t('financeSettings.invoicing.defaultNotes')}>
            <textarea
              id={fieldId('invoiceNotes')}
              value={form.invoiceNotes}
              maxLength={2000}
              rows={3}
              disabled={!canManage}
              onChange={(e) => set('invoiceNotes', e.target.value)}
              style={{ ...inputStyle, resize: 'vertical', fontFamily: 'inherit' }}
            />
          </Field>
          <ReadOnly
            label={t('financeSettings.invoicing.defaultTaxRate')}
            value={`${taxRate}%`}
            hint={t('financeSettings.invoicing.taxHint')}
          >
            {canManageTax && (
              <Link
                to="/finance/tax"
                className="text-xs font-medium underline underline-offset-2"
                style={{ color: 'var(--finance-accent)' }}
              >
                {t('financeSettings.invoicing.manageTax')}
              </Link>
            )}
          </ReadOnly>
        </Card>

        <Card title={t('financeSettings.accounting.heading')}>
          <ReadOnly
            label={t('financeSettings.accounting.currency')}
            value={data.currency}
            hint={t('financeSettings.accounting.currencyHint')}
          />
        </Card>

        <Card title={t('financeSettings.shortcuts.heading')}>
          <div className="flex flex-col gap-2">
            <ShortcutRow label={t('financeSettings.shortcuts.globalSearch')} keys={['cmd', 'k']} />
            <ShortcutRow label={t('financeSettings.shortcuts.newInvoice')} keys={['n']} />
            <ShortcutRow label={t('financeSettings.shortcuts.newExpense')} keys={['e']} />
            <ShortcutRow label={t('financeSettings.shortcuts.focusSearch')} keys={['/']} />
          </div>
        </Card>
      </div>
    </form>
  );
};

export default FinanceSettings;

const Card: React.FC<{ title: React.ReactNode; children: React.ReactNode }> = ({
  title,
  children,
}) => (
  <section className="min-w-0 p-4 sm:p-5" style={cardStyle}>
    <h3 className="mb-3.5 text-sm font-bold" style={{ color: 'var(--hub-text)' }}>
      {title}
    </h3>
    <div className="flex flex-col gap-3">{children}</div>
  </section>
);

const Field: React.FC<{ id: string; label: string; children: React.ReactNode }> = ({
  id,
  label,
  children,
}) => (
  <div className="flex flex-col gap-1.5">
    <label htmlFor={id} style={labelStyle}>
      {label}
    </label>
    {children}
  </div>
);

const ReadOnly: React.FC<{
  label: string;
  value: string;
  hint: string;
  children?: React.ReactNode;
}> = ({ label, value, hint, children }) => (
  <div className="flex flex-col gap-1.5">
    <span style={labelStyle}>{label}</span>
    <span dir="ltr" className="text-sm font-semibold" style={{ color: 'var(--hub-text)' }}>
      {value}
    </span>
    <span className="text-xs" style={{ color: 'var(--hub-text-muted)' }}>
      {hint}
    </span>
    {children}
  </div>
);

const ShortcutRow: React.FC<{ label: string; keys: string[] }> = ({ label, keys }) => (
  <div
    className="flex items-center justify-between py-1.5"
    style={{ borderBottom: '1px solid var(--hub-border)' }}
  >
    <span className="text-[13px]" style={{ color: 'var(--hub-text-muted)' }}>
      {label}
    </span>
    <div className="flex gap-1">
      {keys.map((k) => (
        <kbd
          key={k}
          className="rounded-md px-2 py-0.5 text-[11px] uppercase"
          style={{
            background: 'var(--hub-hover)',
            border: '1px solid var(--hub-border)',
            color: 'var(--hub-text)',
          }}
        >
          {k}
        </kbd>
      ))}
    </div>
  </div>
);
