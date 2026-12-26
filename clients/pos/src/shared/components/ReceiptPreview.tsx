import React from 'react';
import { useTranslation } from 'react-i18next';
import type { Receipt } from '../types/pos';
import { useSettingsStore } from '../stores/settingsStore';
import { formatCurrency, formatDate } from '../utils/format';
import { receiptOrderNumbers } from '../utils/orderNumber';
import {
  printedPaymentMethod,
  receiptAmountPaid,
  receiptBalanceDue,
} from '../../features/payment/receiptArtifact';
import RenniliQrCode from '../../features/rennili/RenniliQrCode';
import { PRINTED_QR_CAPTION, printedRenniliLink } from '../../features/rennili/printedQr';

// What the native printer prints when the venue set no footer.
const DEFAULT_FOOTER = 'Thank you for your visit!';

interface ReceiptPreviewProps {
  receipt: Receipt;
  businessName?: string;
  /** Shows the Rennili QR the printed receipt carries. */
  renniliUrl?: string | null;
}

const ReceiptPreview: React.FC<ReceiptPreviewProps> = ({ receipt, businessName, renniliUrl }) => {
  const { t } = useTranslation();
  const footer = useSettingsStore((s) => s.receiptFooter);
  const numbers = receiptOrderNumbers(receipt);
  return (
    <div className="bg-white text-black w-[320px] mx-auto p-4 font-mono text-xs shadow-lg print:shadow-none">
      <div className="text-center mb-2">
        <div className="font-bold text-sm">{businessName ?? 'Receipt'}</div>
        <div className="text-[10px]">{formatDate(receipt.printedAt, 'en')}</div>
        <div className="mt-1 text-2xl font-bold leading-tight">Order #{numbers.short}</div>
        {numbers.full !== numbers.short && <div className="text-[10px]">{numbers.full}</div>}
      </div>
      {receipt.note && (
        <div role="note" className="my-3 border-2 border-black px-2 py-1.5 font-bold">
          <p className="text-[10px] tracking-wide">{t('orders.notes.heading')}</p>
          <p dir="auto" className="text-sm leading-snug whitespace-pre-line break-words">
            {receipt.note}
          </p>
        </div>
      )}
      <div className="border-t border-dashed border-black my-2" />
      <div className="space-y-1">
        {receipt.items.map((it, idx) => (
          <div key={idx}>
            <div className="flex justify-between">
              <span>
                {it.qty}× {it.name}
              </span>
              <span>{formatCurrency(it.price * it.qty)}</span>
            </div>
            {it.note && (
              <p className="flex gap-1 ps-3 font-bold">
                <span aria-hidden="true">{'>>'}</span>
                <bdi className="min-w-0 whitespace-pre-line break-words">{it.note}</bdi>
              </p>
            )}
          </div>
        ))}
      </div>
      {receipt.deliveryAddress && (
        <>
          <div className="border-t border-dashed border-black my-2" />
          <p className="whitespace-pre-line break-words">
            {t('orders.notes.addressLabel')} <bdi>{receipt.deliveryAddress}</bdi>
          </p>
        </>
      )}
      <div className="border-t border-dashed border-black my-2" />
      <div className="flex justify-between font-bold">
        <span>Total</span>
        <span>{formatCurrency(receipt.total)}</span>
      </div>
      {receipt.payments.length > 0 && (
        <div className="mt-2 space-y-1">
          {receipt.payments.map((p) => (
            <div key={p.id} className="flex justify-between text-[10px]">
              <span>{printedPaymentMethod(p.method)}</span>
              <span>{formatCurrency(p.amount)}</span>
            </div>
          ))}
        </div>
      )}
      {receipt.paymentStatus === 'unpaid' && (
        <p className="mt-2 text-center font-bold">NOT PAID</p>
      )}
      {receipt.paymentStatus === 'partial' && (
        <div className="mt-1 flex justify-between font-bold">
          <span>Balance due</span>
          <span>{formatCurrency(receiptBalanceDue(receipt))}</span>
        </div>
      )}
      {receipt.paymentStatus === 'refunded' && (
        <div className="mt-1 flex justify-between font-bold">
          <span>REFUNDED</span>
          <span>{formatCurrency(-receiptAmountPaid(receipt))}</span>
        </div>
      )}
      <div className="border-t border-dashed border-black my-2" />
      <p className="text-center text-[10px] whitespace-pre-line break-all">
        {footer.trim() || DEFAULT_FOOTER}
      </p>
      {renniliUrl && (
        <div className="mt-3 flex flex-col items-center gap-1 text-center" data-testid="receipt-rennili-qr">
          <p className="text-[10px]">{PRINTED_QR_CAPTION}</p>
          <RenniliQrCode url={renniliUrl} size={112} />
          <p className="text-[8px] break-all">{printedRenniliLink(renniliUrl)}</p>
        </div>
      )}
    </div>
  );
};

export default ReceiptPreview;
