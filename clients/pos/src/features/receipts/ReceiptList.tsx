import { createOneKitClient } from '@voxire/api';
import { OrderServiceClient } from '@voxire/voxie/pos/orders/v1/client';
import React, { useEffect, useMemo, useState } from 'react';
import { Calculator, Pointer } from 'lucide-react';
import { useTranslation } from 'react-i18next';
import { toast } from 'sonner';
import ScreenLayout from '../../layouts/ScreenLayout';
import SearchBar from '../../shared/components/SearchBar';
import EmptyState from '../../shared/components/EmptyState';
import Skeleton from '../../shared/components/Skeleton';
import ReceiptPreview from '../../shared/components/ReceiptPreview';
import PrintButton from '../../shared/components/PrintButton';
import { useReceipts } from './useReceipts';
import { buildReceiptFromOrder } from './orderReceipt';
import { useBusinessName } from '../../shared/hooks/useBusinessName';
import { formatCurrency, formatDate } from '../../shared/utils/format';
import type { Receipt } from '../../shared/types/pos';

const orderClient = createOneKitClient(OrderServiceClient, 'pos');

const ReceiptsScreen: React.FC = () => {
  const { t, i18n } = useTranslation();
  const { receipts, loading, email } = useReceipts();
  const businessName = useBusinessName();
  const [search, setSearch] = useState('');
  const [selected, setSelected] = useState<(Receipt & { remote?: boolean }) | null>(null);
  const [emailInput, setEmailInput] = useState('');

  useEffect(() => {
    if (!selected?.remote) return;
    const numericId = Number(selected.id);
    if (!Number.isInteger(numericId) || numericId <= 0) return;

    let cancelled = false;
    void orderClient
      .getOrderDetail({ orderId: selected.id })
      .then((res) => {
        if (cancelled || !res.order) return;
        const { items, note, deliveryAddress, payments, paymentStatus } = buildReceiptFromOrder(res.order);
        setSelected((current) => {
          if (!current?.remote || current.id !== selected.id) return current;
          return {
            ...current,
            items: items.length ? items.map((item, index) => {
              const summary = current.items[index];
              if (item.note || !summary?.note || item.name !== summary.name ||
                  item.qty !== summary.qty || item.price !== summary.price) return item;
              return { ...item, note: summary.note };
            }) : current.items,
            note: note ?? current.note,
            deliveryAddress: deliveryAddress ?? current.deliveryAddress,
            payments,
            paymentStatus,
          };
        });
      })
      .catch(() => {
        // Non-fatal: keep summary receipt if detail lookup fails.
      });
    return () => {
      cancelled = true;
    };
  }, [selected?.id, selected?.remote]);

  const searchTerm = search.trim().toLowerCase();
  const filtered = useMemo(
    () =>
      receipts.filter(
        (r) =>
          !searchTerm ||
          r.orderId.toLowerCase().includes(searchTerm) ||
          (r.customerName ?? '').toLowerCase().includes(searchTerm)
      ),
    [receipts, searchTerm]
  );

  const send = async (id: string) => {
    const ok = await email(id, emailInput);
    if (ok) toast.success(t('receipts.emailed'));
    else toast.error(t('receipts.emailFailed'));
    setEmailInput('');
  };

  return (
    <ScreenLayout title={t('receipts.title')}>
      <div className="p-5 grid grid-cols-1 lg:grid-cols-2 gap-4">
        <div className="space-y-3">
          <SearchBar value={search} onChange={setSearch} placeholder={t('receipts.searchPlaceholder')} />
          {loading ? (
            <Skeleton rows={8} />
          ) : filtered.length === 0 ? (
            <EmptyState icon={Calculator} title={t('receipts.empty')} />
          ) : (
            <ul className="space-y-2">
              {filtered.map((r) => (
                <li
                  key={r.id}
                  onClick={() => setSelected((current) =>
                    current?.remote && current.id === r.id && 'remote' in r ? current : r
                  )}
                  className={`cursor-pointer p-3 rounded-lg border transition ${
                    selected?.id === r.id
                      ? 'border-white/30 bg-white/10'
                      : 'bg-pos-card border-pos-border hover:border-white/20'
                  }`}
                >
                  <div className="flex justify-between">
                    <span className="text-sm font-semibold text-pos-text">
                      {t('orders.orderNumber', { number: r.orderId })}
                    </span>
                    <span className="text-sm text-pos-text">{formatCurrency(r.total)}</span>
                  </div>
                  <div className="text-[10px] text-pos-muted">{formatDate(r.printedAt, i18n.language)}</div>
                </li>
              ))}
            </ul>
          )}
        </div>
        <div className="space-y-3">
          {selected ? (
            <>
              <div id="receipt-target">
                <ReceiptPreview receipt={selected} businessName={businessName} />
              </div>
              <div className="flex flex-wrap gap-2">
                <PrintButton targetId="receipt-target" />
                <input
                  value={emailInput}
                  onChange={(e) => setEmailInput(e.target.value)}
                  placeholder={t('receipts.emailPlaceholder')}
                  className="flex-1 h-12 px-4 rounded-lg bg-white/8 border border-pos-border text-pos-text outline-none focus:border-white/25"
                />
                <button
                  onClick={() => send(selected.id)}
                  disabled={!emailInput}
                  className="h-12 px-5 rounded-lg bg-white/10 text-pos-text font-semibold disabled:opacity-50"
                >
                  {t('receipts.email')}
                </button>
              </div>
            </>
          ) : (
            <EmptyState icon={Pointer} title={t('receipts.selectReceipt')} />
          )}
        </div>
      </div>
    </ScreenLayout>
  );
};

export default ReceiptsScreen;
