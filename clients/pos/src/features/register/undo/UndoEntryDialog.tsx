import React, { useRef, useState } from 'react';
import { useTranslation } from 'react-i18next';
import { toast } from 'sonner';
import ConfirmModal from '../../../shared/components/ConfirmModal';
import ReasonPicker from '../../../shared/components/ReasonPicker';
import { NO_CHOICE, choiceReady, type ReasonChoice } from '../../../shared/services/reasons/reasonChoice';
import type { CashMovement } from '../../../shared/stores/cashDrawerStore';
import { useCashDrawerStore } from '../../../shared/stores/cashDrawerStore';
import { useCashMovementQueueStore } from '../../../shared/stores/cashMovementQueueStore';
import { useEmployeeSessionStore } from '../../../shared/stores/employeeSessionStore';
import { useRegisterSessionStore } from '../../../shared/stores/registerSessionStore';
import { useTerminalContextStore } from '../../../shared/stores/terminalContextStore';
import { errorText } from '../../../shared/utils/translatableError';
import { syncCashMovementWithApi } from '../../cash-drop/cashMovementQueueSync';
import { closeIdentity } from '../../close-session/closeIdentity';
import { NoOpenRegisterSessionError, resolveOpenSessionId } from '../../close-session/closeSessionWorkflow';
import { useCloseIdentity } from '../../close-session/useCloseIdentity';
import { undoEntry } from './undoWorkflow';

interface UndoEntryDialogProps {
  movement: CashMovement;
  /** What the entry is called, and its amount in its own currency. */
  type: string;
  amount: string;
  drawerCurrency: string | null;
  onClose: () => void;
}

/** Asks why, then undoes the cashier's own entry. It stays in the list and in History. */
const UndoEntryDialog: React.FC<UndoEntryDialogProps> = ({
  movement,
  type,
  amount,
  drawerCurrency,
  onClose,
}) => {
  const { t } = useTranslation();
  const origin = useCloseIdentity();
  const sending = useRef(false);
  const [choice, setChoice] = useState<ReasonChoice>(NO_CHOICE);
  const [submitting, setSubmitting] = useState(false);

  const confirm = async () => {
    if (sending.current || !choiceReady(choice)) return;
    sending.current = true;
    setSubmitting(true);
    const { employee } = useEmployeeSessionStore.getState();
    const { locationId, terminalId } = useTerminalContextStore.getState();
    try {
      const { queued } = await undoEntry({
        movement,
        movements: useCashDrawerStore.getState().movements,
        drawerCurrency,
        choice,
        context: {
          branchId: locationId,
          terminalId,
          employeeId: Number(employee?.id) || null,
          operatorToken: employee?.operatorToken ?? null,
          activeSessionId: useRegisterSessionStore.getState().activeSession?.id ?? null,
          origin,
          resolveSessionId: resolveOpenSessionId,
        },
        syncMovement: syncCashMovementWithApi,
        enqueueMovement: useCashMovementQueueStore.getState().enqueue,
      });
      if (origin !== closeIdentity()) return;
      const message = t('register.undo.undone', { type, amount });
      if (queued) toast.warning(t('register.queued', { message }));
      else toast.success(message);
      onClose();
    } catch (error) {
      if (origin !== closeIdentity()) return;
      toast.error(
        error instanceof NoOpenRegisterSessionError
          ? t('closeSession.noOpenSession')
          : errorText(error, t, 'register.undo.errors.failed')
      );
    } finally {
      sending.current = false;
      setSubmitting(false);
    }
  };

  return (
    <ConfirmModal
      open
      title={t('register.undo.title')}
      message={t('register.undo.message', { type, amount })}
      confirmText={t('register.undo.confirm')}
      pending={submitting}
      confirmDisabled={!choiceReady(choice)}
      onConfirm={() => void confirm()}
      onCancel={onClose}
    >
      <ReasonPicker kind="correction" value={choice} onChange={setChoice} disabled={submitting} />
    </ConfirmModal>
  );
};

export default UndoEntryDialog;
