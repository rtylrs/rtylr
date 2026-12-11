import React, { useEffect, useState } from 'react';
import { AlertTriangle, Download, Trash2 } from 'lucide-react';
import { toast } from 'sonner';
import ConfirmModal from './ConfirmModal';
import { useCapabilities } from '../hooks/useCapabilities';
import { useUserStore } from '../stores/userStore';
import { formatCurrency } from '../utils/format';
import {
  buildLegacyQuarantineExportJson,
  discardLegacyQuarantine,
  onLegacyQuarantineChange,
  readLegacyQuarantine,
  type LegacyQuarantineRecord,
} from '../services/storage/legacyQuarantine';

function downloadJson(filename: string, content: string): void {
  const blob = new Blob([content], { type: 'application/json' });
  const url = URL.createObjectURL(blob);
  const link = document.createElement('a');
  link.href = url;
  link.download = filename;
  document.body.appendChild(link);
  link.click();
  document.body.removeChild(link);
  URL.revokeObjectURL(url);
}

export const LegacyQuarantineBanner: React.FC = () => {
  const { role } = useCapabilities();
  const effectiveAccess = useUserStore((s) => s.effectiveAccess);
  const [record, setRecord] = useState<LegacyQuarantineRecord | null>(() => readLegacyQuarantine());
  const [confirmingDiscard, setConfirmingDiscard] = useState(false);

  useEffect(() => {
    setRecord(readLegacyQuarantine());
    return onLegacyQuarantineChange(setRecord);
  }, []);

  const isManager =
    role.toLowerCase() === 'manager' ||
    role.toLowerCase() === 'admin' ||
    role.toLowerCase() === 'owner' ||
    effectiveAccess?.isOwner === true ||
    effectiveAccess?.isAdmin === true;

  if (!isManager || !record || record.summary.totalItems === 0) {
    return null;
  }

  const { summary } = record;
  const parts: string[] = [];
  if (summary.ordersCount > 0) {
    parts.push(
      `${summary.ordersCount} queued order${summary.ordersCount === 1 ? '' : 's'} (${formatCurrency(summary.ordersTotal)})`
    );
  }
  if (summary.cashMovementsCount > 0) {
    parts.push(
      `${summary.cashMovementsCount} cash movement${summary.cashMovementsCount === 1 ? '' : 's'} (${formatCurrency(summary.cashMovementsTotal)})`
    );
  }
  if (summary.sessionClosesCount > 0) {
    parts.push(
      `${summary.sessionClosesCount} session close${summary.sessionClosesCount === 1 ? '' : 's'}`
    );
  }
  if (summary.heldOrdersCount > 0) {
    parts.push(
      `${summary.heldOrdersCount} held order${summary.heldOrdersCount === 1 ? '' : 's'} (${formatCurrency(summary.heldOrdersTotal)})`
    );
  }
  if (summary.cartItemsCount > 0) {
    parts.push(
      `${summary.cartItemsCount} cart item${summary.cartItemsCount === 1 ? '' : 's'} (${formatCurrency(summary.cartTotal)})`
    );
  }

  const handleExport = (): void => {
    downloadJson('pos-unsent-items-quarantine.json', buildLegacyQuarantineExportJson(record));
    toast.success('Quarantined items exported');
  };

  const handleDiscard = (): void => {
    discardLegacyQuarantine();
    setConfirmingDiscard(false);
    toast.success('Quarantined pre-update items discarded');
  };

  return (
    <>
      <div
        role="region"
        aria-label="Quarantined pre-update POS items"
        className="px-4 py-3 bg-amber-500/15 border-b border-amber-500/30 text-pos-text flex flex-wrap items-center justify-between gap-3"
      >
        <div className="flex items-start gap-2.5 min-w-0">
          <AlertTriangle className="w-4 h-4 text-amber-400 shrink-0 mt-0.5" />
          <div className="text-xs leading-relaxed">
            <div className="font-semibold">
              Unsent items from before this update were quarantined and not sent
            </div>
            <div className="text-pos-muted">
              {parts.join(' · ')}
              {summary.totalAmount > 0 ? ` — Total ${formatCurrency(summary.totalAmount)}` : ''}.
              Export them for manual review or discard once reconciled.
            </div>
          </div>
        </div>
        <div className="flex items-center gap-2 shrink-0">
          <button
            type="button"
            onClick={handleExport}
            className="h-8 px-3 rounded-lg bg-white/10 hover:bg-white/15 text-xs font-semibold flex items-center gap-1.5"
          >
            <Download className="w-3.5 h-3.5" />
            Export JSON
          </button>
          <button
            type="button"
            onClick={() => setConfirmingDiscard(true)}
            className="h-8 px-3 rounded-lg bg-destructive/90 hover:bg-destructive text-white text-xs font-semibold flex items-center gap-1.5"
          >
            <Trash2 className="w-3.5 h-3.5" />
            Discard
          </button>
        </div>
      </div>
      <ConfirmModal
        open={confirmingDiscard}
        title="Discard quarantined items?"
        message="This permanently removes the pre-update unsent items from this terminal. Export them first if you still need a copy."
        confirmText="Discard"
        danger
        onCancel={() => setConfirmingDiscard(false)}
        onConfirm={handleDiscard}
      />
    </>
  );
};
