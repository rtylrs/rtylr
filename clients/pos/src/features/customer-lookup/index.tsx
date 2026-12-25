import { createOneKitClient } from '@voxire/api';
import { CustomerServiceClient } from '@voxire/voxie/pos/customer/v1/client';
import React, { useState } from 'react';
import { AlertTriangle, ReceiptText, Search, User, UserPlus, X } from 'lucide-react';
import { useTranslation } from 'react-i18next';
import { Link, useNavigate } from 'react-router-dom';
import { toast } from 'sonner';
import { FLAG_KEYS, useFeatureFlag } from '@voxire/config';
import ScreenLayout from '../../layouts/ScreenLayout';
import SearchBar from '../../shared/components/SearchBar';
import EmptyState from '../../shared/components/EmptyState';
import Skeleton from '../../shared/components/Skeleton';
import { useCustomerLookup } from './useCustomerLookup';
import { useCartStore } from '../../shared/stores/cartStore';
import { buildCustomerAttachment, CUSTOMER_ATTACHMENT_ERROR } from './customerLookupWorkflow';

const customerClient = createOneKitClient(CustomerServiceClient, 'pos');

const CustomerLookupScreen: React.FC = () => {
  const { t } = useTranslation();
  const navigate = useNavigate();
  // Statements are part of the POS Register and ship dark with it.
  const statementsEnabled = useFeatureFlag(FLAG_KEYS.APP_POS_REGISTER);
  const { query, setQuery, results, loading, error } = useCustomerLookup();
  const setCustomer = useCartStore((s) => s.setCustomer);
  const currentCustomerId = useCartStore((s) => s.customerId);
  const currentCustomerName = useCartStore((s) => s.customerName);

  const [showCreate, setShowCreate] = useState(false);
  const [firstName, setFirstName] = useState('');
  const [lastName, setLastName] = useState('');
  const [phone, setPhone] = useState('');
  const [email, setEmail] = useState('');
  const [marketingOptIn, setMarketingOptIn] = useState(false);
  const [creating, setCreating] = useState(false);

  const attach = (id: string, name: string): void => {
    try {
      const attachment = buildCustomerAttachment({ id, name });
      setCustomer(attachment.customerId, attachment.customerName);
      toast.success(t('customerLookup.attached', { name: attachment.customerName }));
    } catch (error) {
      if (error instanceof Error && error.message === CUSTOMER_ATTACHMENT_ERROR) {
        toast.error(t('customerLookup.invalidCustomer'));
      } else {
        toast.error(error instanceof Error ? error.message : t('customerLookup.attachFailed'));
      }
      return;
    }
    navigate(-1);
  };

  const handleCreate = async (e: React.FormEvent): Promise<void> => {
    e.preventDefault();
    const trimmedFirst = firstName.trim();
    if (!trimmedFirst) {
      toast.error(t('customerLookup.form.firstNameRequired'));
      return;
    }
    setCreating(true);
    try {
      const res = await customerClient.createCustomer({
        firstName: trimmedFirst,
        ...(lastName.trim() ? { lastName: lastName.trim() } : {}),
        ...(phone.trim() ? { phone: phone.trim() } : {}),
        ...(email.trim() ? { email: email.trim() } : {}),
        marketingOptIn,
      });
      const created = res.customer;
      const fullName = `${created?.firstName ?? trimmedFirst} ${created?.lastName ?? lastName.trim()}`.trim();
      // The next customer has to agree for themselves.
      setMarketingOptIn(false);
      if (created?.id) {
        attach(String(created.id), fullName);
      } else {
        toast.success(t('customerLookup.created', { name: fullName }));
        setShowCreate(false);
      }
    } catch (err) {
      const ex = err as { response?: { data?: { message?: string } }; message?: string };
      toast.error(ex?.response?.data?.message ?? ex?.message ?? t('customerLookup.createFailed'));
    } finally {
      setCreating(false);
    }
  };

  return (
    <ScreenLayout
      title={t('shared.commandPalette.customerLookup')}
      actions={
        <button
          type="button"
          onClick={() => setShowCreate((open) => !open)}
          className={`h-10 px-3.5 rounded-lg text-xs font-semibold inline-flex items-center gap-1.5 transition-colors ${
            showCreate
              ? 'bg-pos-text text-pos-bg'
              : 'bg-white/10 text-pos-text hover:bg-white/20'
          }`}
        >
          <UserPlus className="h-4 w-4" aria-hidden="true" />
          {showCreate ? t('customerLookup.closeForm') : t('customerLookup.newCustomer')}
        </button>
      }
    >
      <div className="p-5 space-y-4 max-w-3xl">
        {currentCustomerId && currentCustomerName && (
          <div className="rounded-xl bg-emerald-500/10 border border-emerald-500/30 px-4 py-3 flex items-center justify-between gap-3">
            <div className="min-w-0">
              <p className="text-[10px] font-semibold uppercase tracking-wide text-emerald-300">
                {t('customerLookup.attachedToOrder')}
              </p>
              <p className="text-sm font-semibold text-pos-text truncate">{currentCustomerName}</p>
            </div>
            <button
              type="button"
              onClick={() => {
                setCustomer(null, null);
                toast.success(t('customerLookup.detached'));
              }}
              className="h-8 px-3 rounded-lg bg-white/10 hover:bg-white/20 text-xs font-semibold text-pos-text inline-flex items-center gap-1"
            >
              <X className="h-3.5 w-3.5" aria-hidden="true" />
              {t('pos.order.detachCustomer')}
            </button>
          </div>
        )}

        {showCreate && (
          <form
            onSubmit={(e) => void handleCreate(e)}
            className="rounded-xl bg-pos-card border border-pos-border p-4 space-y-3"
          >
            <h2 className="text-sm font-bold text-pos-text">{t('customerLookup.form.title')}</h2>
            <div className="grid grid-cols-1 sm:grid-cols-2 gap-3">
              <input
                value={firstName}
                onChange={(e) => setFirstName(e.target.value)}
                placeholder={t('customerLookup.form.firstNamePlaceholder')}
                aria-label={t('customerLookup.form.firstName')}
                className="h-11 px-3.5 rounded-lg bg-white/8 border border-pos-border text-sm text-pos-text outline-none focus:border-white/25"
              />
              <input
                value={lastName}
                onChange={(e) => setLastName(e.target.value)}
                placeholder={t('customerLookup.form.lastName')}
                aria-label={t('customerLookup.form.lastName')}
                className="h-11 px-3.5 rounded-lg bg-white/8 border border-pos-border text-sm text-pos-text outline-none focus:border-white/25"
              />
              <input
                type="tel"
                value={phone}
                onChange={(e) => setPhone(e.target.value)}
                placeholder={t('customerLookup.form.phone')}
                aria-label={t('customerLookup.form.phone')}
                className="h-11 px-3.5 rounded-lg bg-white/8 border border-pos-border text-sm text-pos-text outline-none focus:border-white/25"
              />
              <input
                type="email"
                value={email}
                onChange={(e) => setEmail(e.target.value)}
                placeholder={t('customerLookup.form.email')}
                aria-label={t('customerLookup.form.email')}
                className="h-11 px-3.5 rounded-lg bg-white/8 border border-pos-border text-sm text-pos-text outline-none focus:border-white/25"
              />
            </div>
            <label className="flex min-h-11 items-center gap-3 text-sm text-pos-text">
              <input
                type="checkbox"
                checked={marketingOptIn}
                onChange={(e) => setMarketingOptIn(e.target.checked)}
                className="h-5 w-5"
              />
              {t('customerLookup.form.marketingOptIn')}
            </label>
            <button
              type="submit"
              disabled={creating || !firstName.trim()}
              className="h-11 px-5 rounded-lg bg-pos-text text-pos-bg text-sm font-bold disabled:opacity-50"
            >
              {creating ? t('customerLookup.form.creating') : t('customerLookup.form.submit')}
            </button>
          </form>
        )}

        <SearchBar
          value={query}
          onChange={setQuery}
          placeholder={t('customerLookup.searchPlaceholder')}
        />
        {loading ? (
          <Skeleton rows={5} />
        ) : error ? (
          <EmptyState icon={AlertTriangle} title={t('customerLookup.searchFailed')} message={error} />
        ) : !query ? (
          <EmptyState icon={User} title={t('customerLookup.startTyping')} />
        ) : results.length === 0 ? (
          <EmptyState
            icon={Search}
            title={t('customerLookup.noMatches')}
            message={t('customerLookup.noMatchesHint')}
          />
        ) : (
          <ul className="space-y-2">
            {results.map((c) => (
              <li
                key={c.id}
                className="p-4 rounded-xl bg-pos-card border border-pos-border flex flex-wrap items-center justify-between gap-3"
              >
                <div className="min-w-0">
                  <div className="text-sm font-semibold text-pos-text truncate">{c.name}</div>
                  <div className="text-xs text-pos-muted truncate">
                    {c.phone && <span>{c.phone}</span>}
                    {c.phone && c.email && <span> · </span>}
                    {c.email && <span>{c.email}</span>}
                  </div>
                  {c.loyaltyPoints != null && (
                    <div className="text-[11px] font-medium text-amber-300 mt-0.5">
                      {t('customerLookup.loyaltyPoints', { count: c.loyaltyPoints })}
                    </div>
                  )}
                </div>
                <div className="flex shrink-0 gap-2">
                  {statementsEnabled && c.id && (
                    <Link
                      to={`/customer-statement/${c.id}`}
                      aria-label={t('customerLookup.statementOf', { name: c.name })}
                      className="h-11 px-4 rounded-lg bg-white/10 hover:bg-white/20 text-pos-text text-sm font-semibold inline-flex items-center gap-2"
                    >
                      <ReceiptText className="h-4 w-4" aria-hidden="true" />
                      {t('customerLookup.statement')}
                    </Link>
                  )}
                  <button
                    type="button"
                    onClick={() => attach(c.id, c.name)}
                    className="h-11 px-4 rounded-lg bg-pos-text text-pos-bg text-sm font-semibold"
                  >
                    {String(currentCustomerId ?? '') === c.id ? t('customerLookup.attachedState') : t('customerLookup.attach')}
                  </button>
                </div>
              </li>
            ))}
          </ul>
        )}
      </div>
    </ScreenLayout>
  );
};

export default CustomerLookupScreen;
