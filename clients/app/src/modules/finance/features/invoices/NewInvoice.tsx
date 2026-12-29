import { GuideBeside } from '../../../../shared/components/GuideBeside';
import React, { useEffect, useRef, useState } from 'react';
import { pageTitle } from '../../shared/lib/pageTitle';
import { HelmetContainer } from '@voxire/components';
import { getRouteApi, useNavigate } from '@tanstack/react-router';
import { motion } from 'motion/react';
import { ChevronRight, Plus, ArrowLeft, Save } from 'lucide-react';
import { toast } from 'sonner';
import { getOneKitErrorMessage } from '@voxire/api';
import type { CreateInvoiceRequest } from '@voxire/voxie/finance/invoices/v1/types';
import PageHeader from '../../shared/components/PageHeader';
import ClientSelect, { Client } from '../../shared/components/ClientSelect';
import ConfirmDialog from '../../shared/components/ConfirmDialog';
import { hasEmail } from '../../shared/lib/sendChecks';
import LineItemRow, { LineItem, type MissingField } from '../../shared/components/LineItemRow';
import {
  useSignedContracts,
  type SignedContract,
} from '../../shared/hooks/queries/useSignedContracts';
import { useWorkProjects } from '../../shared/hooks/queries/useWorkProjects';
import TaxBreakdown from '../../shared/components/TaxBreakdown';
import InvoicePreview from '../../shared/components/InvoicePreview';
import { Trans, useTranslation } from 'react-i18next';
import { useCreateInvoice, useInvoiceDetail, useUpdateInvoiceStatus } from './useInvoices';
import {
  cardStyle,
  ghostBtn,
  primaryBtn,
  inputStyle,
  labelStyle,
  ACCENT,
} from '../../shared/lib/tokens';
import { useSettings } from '../../shared/lib/settings';
import { useFinanceSettingsReady } from '../../shared/lib/financeSettingsReady';
import { unwrap } from '@voxire/api';
import { listCrmCustomers } from '../../shared/lib/clients';
import { parseClientsResponse } from '../../shared/schemas/clients';
import { addDays, paymentTermDays, toLocalIso, todayIso } from '../../shared/lib/date';

const newInvoiceRoute = getRouteApi('/business/finance/invoices/new');

const STEPS = ['client', 'items', 'taxAndNotes', 'preview'] as const;

const LINE_COLUMNS = [
  { key: 'description', label: 'financeInvoices.preview.description', align: 'start' },
  { key: 'quantity', label: 'financeInvoices.preview.qty', align: 'end' },
  { key: 'price', label: 'financeInvoices.preview.price', align: 'start' },
  { key: 'tax', label: 'financeInvoices.lineItem.tax', align: 'end' },
  { key: 'total', label: 'financeInvoices.preview.total', align: 'end' },
  { key: 'remove', label: '', align: 'start' },
] as const;

/** What a line needs before its invoice can be saved. */
const missingFields = (item: LineItem): MissingField[] => [
  ...(item.description.trim() ? [] : (['description'] as const)),
  // The server keeps three decimals of a quantity.
  ...(Number(item.quantity.toFixed(3)) > 0 ? [] : (['quantity'] as const)),
  ...(item.unitPrice > 0 ? [] : (['price'] as const)),
];

const NewInvoice: React.FC = () => {
  const { t } = useTranslation('finance');
  const navigate = useNavigate();
  const { clone, client: clientId } = newInvoiceRoute.useSearch();
  const settings = useSettings();
  const settingsReady = useFinanceSettingsReady();
  const [step, setStep] = useState(0);
  const currentStepRef = useRef<HTMLButtonElement>(null);
  const [client, setClient] = useState<Client | null>(null);
  const today = todayIso();
  // Calendar days: 30 times 24 hours lands a day early across a change of clocks.
  const due = toLocalIso(addDays(today, 30));
  const [issuedDate, setIssuedDate] = useState(today);
  const [dueDate, setDueDate] = useState(due);
  const [items, setItems] = useState<LineItem[]>([
    { id: 'l1', description: '', quantity: 1, unitPrice: 0, taxRate: settings.defaultTaxRate },
  ]);
  // Lines a refused save pointed at. A line added later is not marked before
  // anything was typed in it.
  const [refusedLines, setRefusedLines] = useState<string[]>([]);
  const [refusals, setRefusals] = useState(0);
  const linesRef = useRef<HTMLTableSectionElement>(null);
  const [notes, setNotes] = useState(settings.invoiceNotes);
  const [discount, setDiscount] = useState(0);
  const [discountType, setDiscountType] = useState<'fixed' | 'percentage' | 'none'>('none');
  // CRM->FIN-01 (#839): signed contracts offered as one-click prefills.
  const { data: signedContracts } = useSignedContracts();
  const [prefilledContractId, setPrefilledContractId] = useState('');
  // Optional Work project the invoice bills; '' leaves it untagged.
  const { data: workProjects } = useWorkProjects();
  const [projectId, setProjectId] = useState('');
  const [asksEmail, setAsksEmail] = useState(false);
  const createInvoice = useCreateInvoice();
  const updateInvoiceStatus = useUpdateInvoiceStatus();
  const { data: sourceInvoice } = useInvoiceDetail(clone);
  // Create and the Sent transition are one save flow: the invoice-create route
  // is not idempotent, so a second submit before both settle persists a
  // duplicate. Keep the footer disabled until the whole flow is done.
  const saving = createInvoice.isPending || updateInvoiceStatus.isPending;

  // Only a strip too narrow for its steps scrolls, so a wide page never moves.
  useEffect(() => {
    const strip = currentStepRef.current?.parentElement;
    if (!strip || strip.scrollWidth <= strip.clientWidth) return;
    currentStepRef.current?.scrollIntoView?.({ block: 'nearest', inline: 'nearest' });
  }, [step]);

  // The first field to correct takes the focus once its step is on screen, so
  // the page goes there and a screen reader reads its message.
  useEffect(() => {
    if (refusals === 0) return;
    const field = linesRef.current?.querySelector<HTMLInputElement>('[aria-invalid="true"]');
    // Focusing alone stops at the field's edge, with its message still below.
    field?.focus({ preventScroll: true });
    field?.closest('tr')?.scrollIntoView?.({ block: 'center' });
  }, [refusals]);

  useEffect(() => {
    if (sourceInvoice) {
      setClient({
        crmCustomerId: undefined,
        id: sourceInvoice.id,
        name: sourceInvoice.client,
        email: sourceInvoice.clientEmail,
      });
      // A clone is a new invoice: it is issued today, and is due after the
      // same term as its source. Keeping the source's dates backdated its
      // revenue into the source's period.
      const term = paymentTermDays(sourceInvoice.issuedDate, sourceInvoice.dueDate);
      setIssuedDate(today);
      setDueDate(term === null ? due : toLocalIso(addDays(today, term)));
      // An invoice taxed as a whole has its rate on the invoice and none on
      // its lines. A new invoice taxes per line, so its lines take that rate:
      // the server charges both on the same discounted amounts.
      const sourceLines = sourceInvoice.items ?? [];
      const wholeRate = sourceLines.some((item) => (item.taxRate ?? 0) > 0)
        ? 0
        : (sourceInvoice.taxRate ?? 0);
      setItems(
        sourceLines.map((item, index) => ({
          id: `clone-${index}`,
          description: item.description ?? '',
          quantity: item.quantity ?? 1,
          unitPrice: item.unitPrice ?? 0,
          taxRate: wholeRate > 0 ? wholeRate : (item.taxRate ?? settings.defaultTaxRate),
        }))
      );
      setNotes(sourceInvoice.notes ?? settings.invoiceNotes);
      setDiscount(sourceInvoice.discount ?? 0);
      setDiscountType(
        sourceInvoice.discountType === 'percentage' || sourceInvoice.discountType === 'fixed'
          ? sourceInvoice.discountType
          : 'none'
      );
      setProjectId(sourceInvoice.projectId ?? '');
    }
    // Clone prefill only: re-running on the derived defaults (today/due)
    // or settings would wipe in-progress edits, so this intentionally
    // syncs from the clone source alone.
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [sourceInvoice]);

  useEffect(() => {
    if (!clientId || clone) return;
    void unwrap(listCrmCustomers())
      .then((data) => {
        const clients = parseClientsResponse(data);
        const selected = (clients ?? []).find((entry) => entry.id === clientId);
        // The id is resolved against the CRM directory, so this is a verified
        // CRM customer: hydrate the link the same way the manual picker does
        // (ClientSelect.tsx), or the invoice saves without customerId (#840).
        if (selected) setClient({ ...selected, crmCustomerId: selected.id });
      })
      .catch(() => {});
  }, [clientId, clone]);

  const addItem = () =>
    setItems((prev) => [
      ...prev,
      {
        id: `l${prev.length + 1}-${Date.now()}`,
        description: '',
        quantity: 1,
        unitPrice: 0,
        taxRate: settings.defaultTaxRate,
      },
    ]);

  const prefillFromContract = (contract: SignedContract): void => {
    // One line for one billing period of the contract: the value it charges
    // per period, under what was sold.
    setItems([
      {
        id: 'c1',
        description: contract.plan?.trim() || t('finance.invoices.contractLine'),
        quantity: 1,
        unitPrice: Number(contract.value ?? contract.mrr ?? 0),
        taxRate: settings.defaultTaxRate,
      },
    ]);
    setNotes(
      `Prefilled from signed CRM contract #${contract.id}` +
        (contract.signedAt ? ` (signed ${contract.signedAt})` : '') +
        `\n${settings.invoiceNotes}`
    );
  };

  const updateItem = (i: number, item: LineItem) =>
    setItems((prev) => prev.map((it, idx) => (idx === i ? item : it)));

  const removeItem = (i: number) => setItems((prev) => prev.filter((_, idx) => idx !== i));

  const missingIn = (item: LineItem): MissingField[] =>
    refusedLines.includes(item.id) ? missingFields(item) : [];

  const canProceed = () => {
    if (step === 0) return !!client;
    if (step === 1) return items.length > 0 && items.every((it) => missingFields(it).length === 0);
    return true;
  };

  const handleSave = (status: 'Draft' | 'Sent', confirmed = false): void => {
    if (saving || !settingsReady) return;
    if (!client) {
      toast.error(t('financeInvoices.new.selectClientFirst'));
      return;
    }
    const incomplete = items.filter((it) => missingFields(it).length > 0);
    if (incomplete.length > 0) {
      setRefusedLines(incomplete.map((it) => it.id));
      setRefusals((count) => count + 1);
      setStep(STEPS.indexOf('items'));
      return;
    }
    if (status === 'Sent' && !confirmed && !hasEmail(client.email)) {
      setAsksEmail(true);
      return;
    }
    const mappedItems = items.map((it, idx) => ({
      description: it.description,
      quantity: it.quantity,
      unit: 'item',
      unitPrice: it.unitPrice,
      taxRate: it.taxRate,
      discountPct: 0,
      sortOrder: String(idx),
      total: it.quantity * it.unitPrice,
    }));
    const payload: CreateInvoiceRequest = {
      customerId: client.crmCustomerId,
      projectId: projectId || undefined,
      clientName: client.name,
      clientEmail: client.email?.trim() ?? '',
      clientAddress: '',
      clientTaxId: '',
      issueDate: issuedDate,
      dueDate,
      currency: settings.currency,
      // No discount is a fixed discount of zero; the API knows no 'none'.
      discountType: discount > 0 && discountType !== 'none' ? discountType : 'fixed',
      discountValue: discount,
      // Each line carries its own rate. An invoice rate as well would tax
      // every line a second time on the server.
      taxRate: 0,
      notes,
      terms: '',
      items: mappedItems,
    };
    createInvoice.mutate(payload, {
      onSuccess: (created) => {
        // Create always persists a Draft. For "Save & Send", transition it to
        // Sent so the toast isn't lying about what happened.
        // The server numbers the invoice, so the toast names it from the response.
        const number = created.number?.trim() || created.id;
        if (status === 'Sent' && created?.id) {
          updateInvoiceStatus.mutate(
            { id: created.id, status: 'Sent' },
            {
              onSuccess: () => {
                toast.success(t('financeInvoices.new.savedSent', { number }));
                navigate({ to: '/finance/invoices' });
              },
              onError: (error) => {
                toast.error(
                  getOneKitErrorMessage(error, t('financeInvoices.new.sentFailed', { number }))
                );
                navigate({ to: '/finance/invoices' });
              },
            }
          );
          return;
        }
        toast.success(t('financeInvoices.new.savedDraft', { number }));
        navigate({ to: '/finance/invoices' });
      },
      onError: (error) =>
        toast.error(getOneKitErrorMessage(error, t('financeInvoices.new.saveFailed'))),
    });
  };

  return (
    <motion.div
      initial={{ opacity: 0, y: 4 }}
      animate={{ opacity: 1, y: 0 }}
      style={{ display: 'flex', flexDirection: 'column', gap: 20 }}
    >
      <HelmetContainer title={pageTitle(t('financeCommon.pageTitles.newInvoice'))} />
      <PageHeader
        guide="finance.new-invoice"
        title={t('financeInvoices.new.title')}
        breadcrumbs={[
          { label: t('financeNav.invoices'), to: '/finance/invoices' },
          { label: t('financeCommon.new') },
        ]}
      />

      {/* Stepper */}
      <div
        style={{
          ...cardStyle,
          padding: 12,
          display: 'flex',
          alignItems: 'center',
          gap: 8,
          overflowX: 'auto',
          scrollPaddingInline: 12,
        }}
      >
        {STEPS.map((s, i) => (
          <React.Fragment key={s}>
            <button
              ref={step === i ? currentStepRef : undefined}
              type="button"
              aria-current={step === i ? 'step' : undefined}
              onClick={() => setStep(i)}
              style={{
                display: 'flex',
                flexShrink: 0,
                whiteSpace: 'nowrap',
                alignItems: 'center',
                gap: 6,
                padding: '6px 12px',
                borderRadius: 7,
                border: 'none',
                cursor: 'pointer',
                background: step === i ? ACCENT : 'transparent',
                color:
                  step === i ? 'var(--finance-white)' : step > i ? ACCENT : 'var(--hub-text-muted)',
                fontSize: 12,
                fontWeight: 600,
              }}
            >
              <span
                style={{
                  display: 'inline-flex',
                  alignItems: 'center',
                  justifyContent: 'center',
                  width: 18,
                  height: 18,
                  borderRadius: 9,
                  background: step === i ? 'var(--finance-white-overlay)' : 'var(--hub-hover)',
                  fontSize: 10,
                }}
              >
                {i + 1}
              </span>
              {t(`financeInvoices.wizard.steps.${s}`)}
            </button>
            {i < STEPS.length - 1 && (
              <ChevronRight
                size={12}
                className="rtl:rotate-180"
                style={{ color: 'var(--hub-text-dim)', flexShrink: 0 }}
              />
            )}
          </React.Fragment>
        ))}
      </div>

      <div className={`grid grid-cols-1 ${step === 3 ? 'md:grid-cols-2' : ''}`} style={{ gap: 20 }}>
        <div style={{ ...cardStyle, padding: 20 }}>
          {step === 0 && (
            <div style={{ display: 'flex', flexDirection: 'column', gap: 14 }}>
              <div>
                <GuideBeside guide="finance.new-invoice.client" className="gap-4 pe-5 min-h-11">
                  <label style={labelStyle}>{t('financeInvoices.new.client')}</label>
                </GuideBeside>
                <div style={{ marginTop: 6 }}>
                  <ClientSelect value={client} onChange={setClient} />
                </div>
              </div>
              <div
                style={{
                  display: 'grid',
                  gridTemplateColumns: 'repeat(auto-fit, minmax(min(100%, 160px), 1fr))',
                  gap: 12,
                }}
              >
                <div>
                  <label style={labelStyle}>{t('financeInvoices.new.issued')}</label>
                  <input
                    type="date"
                    value={issuedDate}
                    onChange={(e) => setIssuedDate(e.target.value)}
                    style={{ ...inputStyle, marginTop: 6, minWidth: 0 }}
                  />
                </div>
                <div>
                  <label style={labelStyle}>{t('financeInvoices.new.due')}</label>
                  <input
                    type="date"
                    value={dueDate}
                    onChange={(e) => setDueDate(e.target.value)}
                    style={{ ...inputStyle, marginTop: 6, minWidth: 0 }}
                  />
                </div>
              </div>
              <div>
                <GuideBeside guide="finance.new-invoice.project" className="gap-4 pe-5 min-h-11">
                  <label htmlFor="invoice-project" style={labelStyle}>
                    {t('financeInvoices.new.project')}
                  </label>
                </GuideBeside>
                <select
                  id="invoice-project"
                  value={projectId}
                  onChange={(e) => setProjectId(e.target.value)}
                  disabled={!workProjects?.length && !projectId}
                  style={{ ...inputStyle, marginTop: 6 }}
                >
                  <option value="">
                    {workProjects?.length || projectId
                      ? t('financeInvoices.new.noProject')
                      : t('financeInvoices.new.noProjectsAvailable')}
                  </option>
                  {(workProjects ?? []).map((project) => (
                    <option key={project.id} value={project.id}>
                      {project.name}
                    </option>
                  ))}
                  {projectId && !workProjects?.some((project) => project.id === projectId) && (
                    <option value={projectId}>
                      {t('financeInvoices.new.projectFallback', { id: projectId })}
                    </option>
                  )}
                </select>
                <div style={{ marginTop: 4, fontSize: 11, color: 'var(--hub-text-dim)' }}>
                  {t('financeInvoices.new.projectHint')}
                </div>
              </div>
            </div>
          )}

          {step === 1 && (
            <div>
              {signedContracts && signedContracts.length > 0 && (
                <div
                  style={{
                    ...cardStyle,
                    padding: 12,
                    marginBottom: 14,
                    display: 'flex',
                    alignItems: 'center',
                    gap: 10,
                    flexWrap: 'wrap',
                  }}
                >
                  <GuideBeside guide="finance.new-invoice.contract" className="gap-4 pe-5 min-h-11">
                    <label
                      htmlFor="contract-prefill"
                      style={{ fontSize: 12, color: 'var(--hub-text-muted)', fontWeight: 500 }}
                    >
                      {t('finance.invoices.prefillFromContract')}
                    </label>
                  </GuideBeside>
                  <select
                    id="contract-prefill"
                    value={prefilledContractId}
                    onChange={(e) => {
                      const id = e.target.value;
                      setPrefilledContractId(id);
                      const c = signedContracts.find((x) => x.id === id);
                      if (c) prefillFromContract(c);
                    }}
                    style={{
                      padding: '7px 10px',
                      borderRadius: 8,
                      border: '1px solid var(--hub-border)',
                      background: 'var(--hub-surface)',
                      color: 'var(--hub-text)',
                      fontSize: 16,
                      minWidth: 'min(100%, 220px)',
                      maxWidth: '100%',
                    }}
                  >
                    <option value="">{t('finance.invoices.chooseContract')}</option>
                    {signedContracts.map((c) => (
                      <option key={c.id} value={c.id}>
                        {`${c.plan || t('finance.invoices.contractLine')} — ${t(
                          `finance.invoices.contractValue.${c.billing ?? 'monthly'}`,
                          { amount: c.value ?? c.mrr ?? '0' }
                        )}${c.signedAt ? ` (${c.signedAt})` : ''}`}
                      </option>
                    ))}
                  </select>
                </div>
              )}
              {items.some((it) => missingIn(it).length > 0) && (
                <div
                  role="alert"
                  style={{
                    padding: '10px 12px',
                    marginBottom: 14,
                    borderRadius: 8,
                    border: '1px solid var(--finance-danger-border)',
                    background: 'var(--finance-danger-subtle)',
                    fontSize: 13,
                    color: 'var(--hub-text)',
                  }}
                >
                  {t('financeInvoices.new.linesIncomplete')}
                </div>
              )}
              <div className="sm:overflow-x-auto">
                <table
                  role="table"
                  className="block sm:table sm:min-w-[640px] md:min-w-0"
                  style={{ width: '100%', borderCollapse: 'collapse' }}
                >
                  <thead role="rowgroup" className="sr-only sm:not-sr-only sm:table-header-group">
                    <tr role="row" style={{ borderBottom: '1px solid var(--hub-border)' }}>
                      {LINE_COLUMNS.map(({ key, label, align }) => (
                        <th
                          key={key}
                          role="columnheader"
                          className="tracking-[0.06em] [[dir='rtl']_&]:tracking-normal"
                          style={{
                            padding: '8px',
                            textAlign: align,
                            fontSize: 10,
                            textTransform: 'uppercase',
                            color: 'var(--hub-text-dim)',
                          }}
                        >
                          {label && t(label)}
                        </th>
                      ))}
                    </tr>
                  </thead>
                  <tbody ref={linesRef} role="rowgroup" className="block sm:table-row-group">
                    {items.map((it, i) => (
                      <LineItemRow
                        key={it.id}
                        item={it}
                        lineNumber={i + 1}
                        missing={missingIn(it)}
                        onChange={(v) => updateItem(i, v)}
                        onRemove={() => removeItem(i)}
                      />
                    ))}
                  </tbody>
                </table>
              </div>
              <GuideBeside guide="finance.new-invoice.tax" className="gap-4 pe-5 min-h-11">
                <button type="button" style={{ ...ghostBtn, marginTop: 12 }} onClick={addItem}>
                  <Plus size={13} /> Add line item
                </button>
              </GuideBeside>
            </div>
          )}

          {step === 2 && (
            <div style={{ display: 'flex', flexDirection: 'column', gap: 16 }}>
              <TaxBreakdown items={items} discount={discount} discountType={discountType} />
              <div>
                <GuideBeside guide="finance.new-invoice.discount" className="gap-4 pe-5 min-h-11">
                  <label style={labelStyle}>{t('financeInvoices.new.discount')}</label>
                </GuideBeside>
                <input
                  type="number"
                  value={discount}
                  onChange={(e) => {
                    const v = parseFloat(e.target.value);
                    if (!isNaN(v) && v >= 0) {
                      setDiscount(v);
                      if (v > 0) setDiscountType('fixed');
                    }
                  }}
                  style={{ ...inputStyle, marginTop: 6 }}
                />
              </div>
              <div>
                <label style={labelStyle}>{t('financeInvoices.new.notes')}</label>
                <textarea
                  value={notes}
                  onChange={(e) => setNotes(e.target.value)}
                  rows={4}
                  style={{ ...inputStyle, marginTop: 6, resize: 'vertical', fontFamily: 'inherit' }}
                />
              </div>
            </div>
          )}

          {step === 3 && (
            <GuideBeside guide="finance.new-invoice.send" className="gap-4 pe-5 min-h-11">
              <div style={{ color: 'var(--hub-text-muted)', fontSize: 12 }}>
                <Trans
                  t={t}
                  i18nKey="financeInvoices.wizard.previewHint"
                  components={{
                    draft: <strong>{t('financeInvoices.new.saveDraft')}</strong>,
                    send: <strong>{t('financeInvoices.new.saveAndSend')}</strong>,
                  }}
                />
              </div>
            </GuideBeside>
          )}
        </div>

        {step === 3 && (
          <InvoicePreview
            client={client}
            issuedDate={issuedDate}
            dueDate={dueDate}
            items={items}
            notes={notes}
            discount={discount}
            discountType={discountType}
          />
        )}
      </div>

      <div style={{ display: 'flex', flexWrap: 'wrap', justifyContent: 'space-between', gap: 8 }}>
        <button
          type="button"
          style={{ ...ghostBtn, whiteSpace: 'nowrap' }}
          onClick={() => (step === 0 ? navigate({ to: '/finance/invoices' }) : setStep(step - 1))}
        >
          <ArrowLeft size={13} className="rtl:rotate-180" />{' '}
          {step === 0 ? t('financeCommon.cancel') : t('financeCommon.back')}
        </button>
        <div style={{ display: 'flex', flexWrap: 'wrap', gap: 8, marginInlineStart: 'auto' }}>
          {step < STEPS.length - 1 ? (
            <button
              type="button"
              style={{ ...primaryBtn, whiteSpace: 'nowrap' }}
              disabled={!canProceed()}
              onClick={() => setStep(step + 1)}
            >
              {t('financeCommon.next')} <ChevronRight size={13} className="rtl:rotate-180" />
            </button>
          ) : (
            <>
              <button
                type="button"
                style={{
                  ...ghostBtn,
                  whiteSpace: 'nowrap',
                  opacity: saving || !settingsReady ? 0.6 : 1,
                }}
                onClick={() => handleSave('Draft')}
                disabled={saving || !settingsReady}
              >
                <Save size={13} />{' '}
                {saving ? t('finance.invoices.saving') : t('financeInvoices.new.saveDraft')}
              </button>
              <button
                type="button"
                style={{
                  ...primaryBtn,
                  whiteSpace: 'nowrap',
                  opacity: saving || !settingsReady ? 0.6 : 1,
                }}
                onClick={() => handleSave('Sent')}
                disabled={saving || !settingsReady}
              >
                {saving ? t('finance.invoices.saving') : t('financeInvoices.new.saveAndSend')}
              </button>
            </>
          )}
        </div>
      </div>
      <ConfirmDialog
        open={asksEmail}
        onClose={() => setAsksEmail(false)}
        onConfirm={() => handleSave('Sent', true)}
        title={t('financeInvoices.send.noEmailTitle')}
        message={t('financeInvoices.new.noEmail')}
        confirmLabel={t('financeInvoices.send.markSent')}
        focusCancel
      />
    </motion.div>
  );
};

export default NewInvoice;
