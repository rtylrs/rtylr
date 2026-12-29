import React, { useRef } from 'react';
import { useTranslation } from 'react-i18next';
import Modal from '../../shared/components/Modal';
import { ghostBtn, primaryBtn } from '../../shared/lib/tokens';
import type { Invoice } from '../../shared/services/financeApi';

interface IncompleteInvoicesDialogProps {
  incomplete: Invoice[];
  /** How many invoices were selected, the incomplete ones included. */
  total: number;
  onCancel: () => void;
  onSendComplete: () => void;
  onSendAll: () => void;
}

/** Asks which of the selected invoices to send when some have unfinished lines. */
const IncompleteInvoicesDialog: React.FC<IncompleteInvoicesDialogProps> = ({
  incomplete,
  total,
  onCancel,
  onSendComplete,
  onSendAll,
}) => {
  const { t } = useTranslation('financeCommon');
  const cancelRef = useRef<HTMLButtonElement>(null);
  const complete = total - incomplete.length;

  return (
    <Modal
      open
      onClose={onCancel}
      title={t('financeInvoices.send.anywayTitle')}
      width={520}
      initialFocus={cancelRef}
      footer={
        <>
          <button
            ref={cancelRef}
            type="button"
            className="min-h-[44px] sm:min-h-0"
            style={ghostBtn}
            onClick={onCancel}
          >
            {t('financeCommon.cancel')}
          </button>
          <button
            type="button"
            className="min-h-[44px] sm:min-h-0"
            style={complete > 0 ? ghostBtn : primaryBtn}
            onClick={onSendAll}
          >
            {t('financeInvoices.send.all', { number: total })}
          </button>
          {complete > 0 && (
            <button
              type="button"
              className="min-h-[44px] sm:min-h-0"
              style={primaryBtn}
              onClick={onSendComplete}
            >
              {t('financeInvoices.send.onlyComplete', { number: complete })}
            </button>
          )}
        </>
      }
    >
      <div style={{ display: 'flex', flexDirection: 'column', gap: 12, fontSize: 14 }}>
        <p style={{ margin: 0, color: 'var(--hub-text)' }}>
          {t('financeInvoices.send.incompleteInvoices')}
        </p>
        <ul
          className="flex list-none flex-col gap-2"
          style={{ margin: 0, padding: 0, maxHeight: '40vh', overflowY: 'auto', fontSize: 13 }}
        >
          {incomplete.map((invoice) => (
            <li key={invoice.id} className="[overflow-wrap:anywhere]">
              <bdi style={{ fontWeight: 600, color: 'var(--hub-text)' }}>
                {invoice.number?.trim() || invoice.id}
              </bdi>{' '}
              <bdi style={{ color: 'var(--hub-text-muted)' }}>{invoice.client}</bdi>
            </li>
          ))}
        </ul>
        <p style={{ margin: 0, color: 'var(--hub-text-muted)' }}>
          {t('financeInvoices.send.confirmEach')}
        </p>
      </div>
    </Modal>
  );
};

export default IncompleteInvoicesDialog;
