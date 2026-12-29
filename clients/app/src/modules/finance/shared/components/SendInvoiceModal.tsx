import React, { useRef } from 'react';
import { useTranslation } from 'react-i18next';
import { CheckCircle, Send } from 'lucide-react';
import Modal from './Modal';
import { primaryBtn, ghostBtn } from '../lib/tokens';
import { useSendInvoice } from '../hooks/queries/useInvoices';
import { hasEmail } from '../lib/sendChecks';
import type { IncompleteLine } from '../lib/incompleteLines';

interface SendInvoiceModalProps {
  open: boolean;
  onClose: () => void;
  invoiceId: string;
  /** The address on the invoice. Without one nothing is emailed, so the person is asked. */
  clientEmail: string | null | undefined;
  onSent?: () => void;
  /** Lines of a draft to ask about before it is sent. */
  incomplete?: IncompleteLine[];
}

const LINE_TEXT = {
  description: 'financeInvoices.send.lineNoDescription',
  price: 'financeInvoices.send.lineNoPrice',
  both: 'financeInvoices.send.lineNoBoth',
} as const;

const SendInvoiceModal: React.FC<SendInvoiceModalProps> = ({
  open,
  onClose,
  invoiceId,
  clientEmail,
  onSent,
  incomplete = [],
}) => {
  const { t } = useTranslation('financeCommon');
  const { mutate: sendInvoice, isPending: sending } = useSendInvoice();
  const cancelRef = useRef<HTMLButtonElement>(null);
  // A second press can come before the button is drawn as disabled.
  const inFlight = useRef(false);
  const asksLines = incomplete.length > 0;
  const emails = hasEmail(clientEmail);
  const asks = asksLines || !emails;
  const title = (): string => {
    if (!asks) return `Send ${invoiceId}`;
    if (emails) return t('financeInvoices.send.anywayTitle');
    return t(
      asksLines ? 'financeInvoices.send.markAnywayTitle' : 'financeInvoices.send.noEmailTitle'
    );
  };
  const action = (): string => {
    if (!emails) return t('financeInvoices.send.markSent');
    if (asksLines) return t('financeInvoices.send.anyway');
    return sending ? 'Sending...' : 'Send Invoice';
  };

  const handleSend = (): void => {
    if (inFlight.current) return;
    inFlight.current = true;
    sendInvoice(
      { invoiceId, clientEmail },
      {
        onSuccess: () => {
          onSent?.();
          onClose();
        },
        onSettled: () => {
          inFlight.current = false;
        },
      }
    );
  };

  return (
    <Modal
      guide="finance.invoice.send"
      open={open}
      onClose={onClose}
      title={title()}
      width={520}
      initialFocus={asks ? cancelRef : undefined}
      footer={
        <>
          <button
            ref={cancelRef}
            type="button"
            className="min-h-[44px] sm:min-h-0"
            style={ghostBtn}
            onClick={onClose}
            disabled={sending}
          >
            {t('financeCommon.cancel')}
          </button>
          <button
            type="button"
            className="min-h-[44px] sm:min-h-0"
            style={primaryBtn}
            onClick={handleSend}
            disabled={sending}
          >
            {emails ? <Send size={13} /> : <CheckCircle size={13} />}
            {action()}
          </button>
        </>
      }
    >
      <div style={{ display: 'flex', flexDirection: 'column', gap: 12 }}>
        {asksLines && (
          <>
            <p style={{ margin: 0, fontSize: 14, color: 'var(--hub-text)' }}>
              {t('financeInvoices.send.incompleteLines')}
            </p>
            <ul
              className="flex list-none flex-col gap-2"
              style={{ margin: 0, padding: 0, maxHeight: '40vh', overflowY: 'auto', fontSize: 13 }}
            >
              {incomplete.map((line) => (
                <li key={line.number} style={{ color: 'var(--hub-text)' }}>
                  {t(LINE_TEXT[line.missing], { number: line.number })}
                  {line.description && (
                    <>
                      {' '}
                      <bdi
                        className="block [overflow-wrap:anywhere]"
                        style={{ color: 'var(--hub-text-muted)' }}
                      >
                        {line.description}
                      </bdi>
                    </>
                  )}
                </li>
              ))}
            </ul>
          </>
        )}
        <p style={{ margin: 0, color: 'var(--finance-invoice-muted)' }}>
          {t(emails ? 'financeInvoices.send.notice' : 'financeInvoices.send.noEmail')}
        </p>
      </div>
    </Modal>
  );
};

export default SendInvoiceModal;
