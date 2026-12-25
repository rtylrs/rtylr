import { create } from 'zustand';
import { canCrmPermission } from '../../../shared/lib/crmPermissions';
import type { SalesTask } from './model';

/** A call task that was just finished, and the lead or deal it was for. */
export interface FinishedCall {
  taskId: string;
  leadId?: string;
  dealId?: string;
}

interface FinishedCallsState {
  calls: FinishedCall[];
  /** Answered or skipped: the next one, if any, comes up. */
  next: () => void;
}

/** Calls whose outcome has not been asked yet. CallOutcomePrompt asks for one at a time. */
export const useFinishedCalls = create<FinishedCallsState>((set) => ({
  calls: [],
  next: () => set((state) => ({ calls: state.calls.slice(1) })),
}));

/** Asks how the call of a finished task went, when it was a call and the reader may save it. */
export function askCallOutcome(task: Pick<SalesTask, 'id' | 'type' | 'leadId' | 'dealId'>): void {
  const { id: taskId, leadId, dealId } = task;
  if (!taskId || task.type !== 'call' || !(leadId || dealId)) return;
  if (!canCrmPermission('crm:customers:edit')) return;
  const call = dealId ? { taskId, dealId } : { taskId, leadId };
  useFinishedCalls.setState(({ calls }) =>
    calls.some((other) => other.taskId === taskId) ? {} : { calls: [...calls, call] }
  );
}
