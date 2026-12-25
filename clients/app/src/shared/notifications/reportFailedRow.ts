import { Sentry } from '@voxire/observability';
import type { Notification } from '../schemas/notifications';

/** A stack line that names a place in the code: "at fn (file:1:2)" or "fn@file:1:2". */
const FRAME = /^\s*at\s|@.*:\d+:\d+\s*$/;

/**
 * The same failure with none of its words. An error's message may quote the
 * value it failed on, and that value is the reader's own text.
 */
function withoutWords(error: Error): Error {
  const safe = new Error('A notification row could not be drawn');
  safe.name = error.name;
  // Some engines repeat the message at the top of the stack, on as many lines as it has.
  const head = `${error.name}: ${error.message}`;
  const stack = error.stack ?? '';
  const frames = (stack.startsWith(head) ? stack.slice(head.length) : stack)
    .split('\n')
    .filter((line) => FRAME.test(line));
  safe.stack = [`${safe.name}: ${safe.message}`, ...frames].join('\n');
  return safe;
}

/**
 * Reports a notification row that could not be drawn, by its id and event type.
 * Never the title, the body, the error's own message or the trail of console
 * lines before it: React logs the caught error there, message included.
 */
export function reportFailedRow(
  error: Error,
  notification: Pick<Notification, 'id' | 'eventType'>
): void {
  Sentry.withScope((scope) => {
    scope.setExtras({ notificationId: notification.id, eventType: notification.eventType });
    // The trail is kept on a wider scope, so it is taken off the event itself.
    scope.addEventProcessor((event) => ({ ...event, breadcrumbs: [] }));
    Sentry.captureException(withoutWords(error));
  });
}
