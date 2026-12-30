import React, { useEffect, useState } from 'react';
import { Check, Printer } from 'lucide-react';
import { useTranslation } from 'react-i18next';
import { useNavigate } from 'react-router-dom';
import { motion } from 'motion/react';
import { toast } from 'sonner';
import POSLayout from '../../layouts/POSLayout';
import ReceiptPreview from '../../shared/components/ReceiptPreview';
import { useReceiptsStore } from '../../shared/stores/receiptsStore';
import { useSettingsStore } from '../../shared/stores/settingsStore';
import { useBusinessName } from '../../shared/hooks/useBusinessName';
import { printReceipt } from '../../shared/services/hardware/receiptPrinter';
import type { PrinterTransport } from '../../shared/services/hardware/receiptPrinter';
import { receiptOrderNumbers } from '../../shared/utils/orderNumber';
import { formatClockTime } from '../../shared/utils/format';
import { printedPaymentMethod, receiptAmountPaid } from '../payment/receiptArtifact';
import { useReceiptPrinting } from '../payment/finishSale';
import CounterTicketQr from '../rennili/CounterTicketQr';
import { useCounterTicket } from '../rennili/useCounterTicket';

const Receipt: React.FC = () => {
  const { t, i18n } = useTranslation();
  const navigate = useNavigate();
  const receipt = useReceiptsStore((s) => s.receipts[0]);
  const printer = useSettingsStore((s) => s.printer);
  const business = useSettingsStore((s) => s.business);
  const businessName = useBusinessName();
  const receiptFooter = useSettingsStore((s) => s.receiptFooter);
  const [placedAt] = useState(() => new Date());
  const [printing, setPrinting] = useState(false);
  const stillPrinting = useReceiptPrinting();
  const renniliUrl = useCounterTicket(receipt?.counterTicketOrderId);

  const handlePrint = async () => {
    if (!receipt || stillPrinting) return;
    setPrinting(true);
    try {
      const transport: PrinterTransport =
        printer.transport === 'serial'
          ? { type: 'serial', portName: printer.serialPort, baudRate: printer.serialBaudRate }
          : printer.transport === 'network'
            ? { type: 'network', host: printer.networkHost, port: printer.networkPort }
            : { type: 'windows', printerName: printer.name };

      const { short, full } = receiptOrderNumbers(receipt);
      const result = await printReceipt(transport, {
        businessName: businessName ?? 'Receipt',
        businessAddress: business.address || undefined,
        businessPhone: business.phone || undefined,
        orderNumber: short,
        fullOrderNumber: full,
        items: receipt.items.map((it) => ({
          name: it.name,
          quantity: it.qty,
          unitPrice: it.price,
          total: it.price * it.qty,
          modifiers: [],
          notes: it.note,
        })),
        orderNote: receipt.note,
        deliveryAddress: receipt.deliveryAddress,
        subtotal: receipt.total,
        taxAmount: 0,
        discountAmount: 0,
        tipAmount: 0,
        total: receipt.total,
        paymentMethod: printedPaymentMethod(receipt.payments[0]?.method ?? ''),
        amountPaid: receiptAmountPaid(receipt),
        paymentStatus: receipt.paymentStatus ?? (receipt.payments.length > 0 ? 'paid' : 'unpaid'),
        changeDue: 0,
        footerMessage: receiptFooter.trim() || undefined,
        renniliUrl: renniliUrl ?? undefined,
        openDrawer: false,
        drawerPin: printer.drawerPin,
      });

      if (result.status === 'failed') {
        toast.error(t('receipts.printFailed', { error: result.error }));
      } else {
        toast.success(t('receipts.printed'));
      }
    } finally {
      setPrinting(false);
    }
  };

  // Redirect in an effect: navigating during render can update a component
  // while React is rendering another one.
  useEffect(() => {
    if (!receipt) navigate('/');
  }, [receipt, navigate]);

  if (!receipt) {
    return null;
  }

  const numbers = receiptOrderNumbers(receipt);

  return (
    <POSLayout>
      <div className="h-full overflow-y-auto flex p-6">
        <motion.div
          className={`m-auto w-full ${renniliUrl ? 'max-w-3xl md:grid-cols-2 md:items-center md:gap-8' : 'max-w-sm'} grid gap-5 bg-pos-card border border-pos-border rounded-2xl p-6`}
          initial={{ opacity: 0, y: 24 }}
          animate={{ opacity: 1, y: 0 }}
          transition={{ duration: 0.3 }}
        >
          <div className="space-y-5">
            {/* Check */}
            <div className="flex justify-center">
              <motion.div
                className="w-16 h-16 rounded-full bg-emerald-500/15 border-2 border-emerald-500/30 flex items-center justify-center text-emerald-500 text-2xl font-bold"
                initial={{ scale: 0 }}
                animate={{ scale: 1 }}
                transition={{ type: 'spring', damping: 14, delay: 0.15 }}
              >
                <Check className="h-8 w-8" aria-hidden="true" strokeWidth={2.4} />
              </motion.div>
            </div>

            <div className="text-center">
              <h1 className="text-xl font-bold text-pos-text">{t('receipts.orderPlaced')}</h1>
              <p className="mt-2 text-4xl font-bold tabular-nums text-pos-text">#{numbers.short}</p>
              <p className="text-xs text-pos-muted mt-1">
                {numbers.full !== numbers.short ? `${numbers.full} · ` : ''}
                {formatClockTime(placedAt, i18n.language)}
              </p>
            </div>

            {renniliUrl && <CounterTicketQr url={renniliUrl} />}
          </div>

          <div className="space-y-5">
            <ReceiptPreview receipt={receipt} businessName={businessName} renniliUrl={renniliUrl} />

            <div className="flex gap-3">
              <button
                className="flex-1 py-2.5 rounded-xl border border-pos-border text-pos-muted text-sm hover:border-white/20 transition-colors disabled:opacity-50"
                onClick={handlePrint}
                disabled={printing || stillPrinting}
                aria-describedby={stillPrinting ? 'receipt-still-printing' : undefined}
              >
                {printing ? (
                  '...'
                ) : (
                  <span className="inline-flex items-center justify-center gap-2">
                    <Printer className="h-4 w-4" aria-hidden="true" />
                    {t('receipts.print')}
                  </span>
                )}
              </button>
              <button
                className="flex-1 py-2.5 rounded-xl bg-pos-text text-pos-bg text-sm font-semibold hover:opacity-90 transition-opacity"
                onClick={() => {
                  navigate('/');
                }}
              >
                {t('receipts.newOrder')}
              </button>
            </div>
            {stillPrinting && (
              <p id="receipt-still-printing" className="text-center text-sm text-pos-muted">
                {t('receipts.stillPrinting')}
              </p>
            )}
          </div>
        </motion.div>
      </div>
    </POSLayout>
  );
};

export default Receipt;
