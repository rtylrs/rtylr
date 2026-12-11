import { taskV2 } from '../../modules/flow/shared/lib/clients';
import type { Notification } from '../schemas/notifications';
import { kindOf } from './present';

// Answering a notification where it is. Each app posts the reply its own way,
// through its own endpoint, so its access rules apply. Flow is the first; other
// apps join with their events.

/** A generous cap for a quick reply; Flow applies its own rules on top. */
export const MAX_REPLY = 10_000;

/** Whether this notification can be answered from the list. */
export function canReply(
  n: Pick<Notification, 'app' | 'subjectType' | 'subjectId' | 'eventType'>
): boolean {
  const kind = kindOf(n);
  return (
    n.app === 'flow' &&
    n.subjectType === 'task' &&
    Boolean(n.subjectId) &&
    (kind === 'mentioned' || kind === 'commented')
  );
}

/** Posts the reply as a comment on the task. */
export async function sendReply(n: Pick<Notification, 'subjectId'>, text: string): Promise<void> {
  const content = text.trim();
  if (!content || !n.subjectId) throw new Error('empty reply');
  await taskV2.addComment({ taskId: n.subjectId, content: content.slice(0, MAX_REPLY) });
}
