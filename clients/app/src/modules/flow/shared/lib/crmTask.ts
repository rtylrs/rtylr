import { askCallOutcome } from '../../../crm/features/sales/data/finishedCalls';
import type { Task } from '../stores/flowStore';

type CrmTask = NonNullable<Task['crmTask']>;

/** Asks how it went when a task that was just finished was a CRM call. */
export function askFollowUpOutcome(crmTask: CrmTask | undefined): void {
  if (!crmTask) return;
  const { id, type, recordKind, recordId } = crmTask;
  askCallOutcome({ id, type, [recordKind === 'deal' ? 'dealId' : 'leadId']: recordId });
}
