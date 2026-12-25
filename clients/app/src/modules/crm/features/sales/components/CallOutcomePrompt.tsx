import React, { Suspense } from 'react';
import { useFinishedCalls } from '../data/finishedCalls';

const CallOutcomeModal = React.lazy(() => import('./CallOutcomeModal'));

/** Asks how a call went once its task is finished. Work and CRM each have one in their layout. */
export const CallOutcomePrompt: React.FC = () => {
  const call = useFinishedCalls((state) => state.calls[0]);
  const next = useFinishedCalls((state) => state.next);
  if (!call) return null;
  return (
    <Suspense fallback={null}>
      <CallOutcomeModal key={call.taskId} call={call} onClose={next} />
    </Suspense>
  );
};
