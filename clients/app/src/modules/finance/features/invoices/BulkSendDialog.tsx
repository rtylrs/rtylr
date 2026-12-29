import React, { useId, useRef } from 'react';
import { useTranslation } from 'react-i18next';
import Modal from '../../shared/components/Modal';
import { ghostBtn, primaryBtn } from '../../shared/lib/tokens';
import type { Invoice } from '../../shared/services/financeApi';

interface NamedInvoicesProps {
  title: string;
  invoices: Invoice[];
}

const NamedInvoices: React.FC<NamedInvoicesProps> = ({ title, invoices }) => {
  const titleId = useId();
  return (
    <>
      <p id={titleId} style={{ margin: 0, color: 'var(--hub-text)' }}>
        {title}
      </p>
      <ul
        aria-labelledby={titleId}
        className="flex list-none flex-col gap-2"
        style={{ margin: 0, padding: 0, maxHeight: '25vh', overflowY: 'auto', fontSize: 13 }}
      >
        {invoices.map((invoice) => (
          <li key={invoice.id} className="[overflow-wrap:anywhere]">
            <bdi style={{ fontWeight: 600, color: 'var(--hub-text)' }}>
              {invoice.number?.trim() || invoice.id}
            </bdi>{' '}
            <bdi style={{ color: 'var(--hub-text-muted)' }}>{invoice.client}</bdi>
          </li>
        ))}
      </ul>
    </>
  );
};

interface BulkSendDialogProps {
  /** The selected invoices without an address to email. */
  withoutEmail: Invoice[];
  /** The selected drafts with unfinished lines. */
  incomplete: Invoice[];
  /** How many invoices were selected. */
  total: number;
  /** How many of them are in neither list. */
  ready: number;
  /** How many of them have an address. */
  emailed: number;
  onCancel: () => void;
  onSendReady: () => void;
  onSendEmailed: () => void;
  onSendAll: () => void;
}

/** Asks once which of the selected invoices to go on with, and names the doubtful ones. */
const BulkSendDialog: React.FC<BulkSendDialogProps> = ({
  withoutEmail,
  incomplete,
  total,
  ready,
  emailed,
  onCancel,
  onSendReady,
  onSendEmailed,
  onSendAll,
}) => {
  const { t } = useTranslation('financeCommon');
  const cancelRef = useRef<HTMLButtonElement>(null);
  const canLeaveOutEmailless = withoutEmail.length > 0 && emailed > ready;
  const onlyAll = ready === 0 && !canLeaveOutEmailless;
  const readyText = (): string => {
    if (!withoutEmail.length) return t('financeInvoices.send.onlyComplete', { number: ready });
    if (!incomplete.length) return t('financeInvoices.send.onlyEmailed', { number: ready });
    return t('financeInvoices.send.onlyCompleteEmailed', { number: ready });
  };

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
            style={onlyAll ? primaryBtn : ghostBtn}
            onClick={onSendAll}
          >
            {t(withoutEmail.length ? 'financeInvoices.send.goOnAll' : 'financeInvoices.send.all', {
              number: total,
            })}
          </button>
          {canLeaveOutEmailless && (
            <button
              type="button"
              className="min-h-[44px] sm:min-h-0"
              style={ready > 0 ? ghostBtn : primaryBtn}
              onClick={onSendEmailed}
            >
              {t('financeInvoices.send.onlyEmailed', { number: emailed })}
            </button>
          )}
          {ready > 0 && (
            <button
              type="button"
              className="min-h-[44px] sm:min-h-0"
              style={primaryBtn}
              onClick={onSendReady}
            >
              {readyText()}
            </button>
          )}
        </>
      }
    >
      <div style={{ display: 'flex', flexDirection: 'column', gap: 12, fontSize: 14 }}>
        {withoutEmail.length > 0 && (
          <NamedInvoices
            title={t('financeInvoices.send.noEmailInvoices')}
            invoices={withoutEmail}
          />
        )}
        {incomplete.length > 0 && (
          <NamedInvoices
            title={t('financeInvoices.send.incompleteInvoices')}
            invoices={incomplete}
          />
        )}
        <p style={{ margin: 0, color: 'var(--hub-text-muted)' }}>
          {t('financeInvoices.send.confirmEach')}
        </p>
      </div>
    </Modal>
  );
};

export default BulkSendDialog;
