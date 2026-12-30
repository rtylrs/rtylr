import React from 'react';
import { useTranslation } from 'react-i18next';
import { Button, Modal } from '../../../shared/components/ui';
import type { FinishedCall } from '../data/finishedCalls';
import { LogActivityPanel } from './Activity';

/** The task is already finished, so closing this only leaves the outcome empty. */
const CallOutcomeModal: React.FC<{ call: FinishedCall; onClose: () => void }> = ({
  call,
  onClose,
}) => {
  const { t } = useTranslation();
  const { taskId, ...subject } = call;
  return (
    <Modal
      guide="crm.calls.outcome"
      open
      onClose={onClose}
      title={t('crmSales.activity.finishedTitle')}
      footer={
        <Button variant="outline" onClick={onClose}>
          {t('crmSales.activity.skipOutcome')}
        </Button>
      }
    >
      <p className="sales-muted" style={{ margin: '0 0 12px', fontSize: 13 }}>
        {t('crmSales.activity.alreadyLogged', { skip: t('crmSales.activity.skipOutcome') })}
      </p>
      <LogActivityPanel subject={subject} taskId={taskId} compact onLogged={onClose} />
    </Modal>
  );
};

export default CallOutcomeModal;
