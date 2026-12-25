import { describe, it, expect, beforeAll, beforeEach } from 'vitest';
import { Sentry } from '@voxire/observability';
import { reportFailedRow } from './reportFailedRow';

const TITLE = 'Salary review for Rana';
const BODY = 'Private words of the comment';
const notification = { id: '41', eventType: 'flow.task.commented' };

// The real client, stopped at the last step before sending.
const sent: unknown[] = [];
beforeAll(() => {
  Sentry.init({
    dsn: 'https://public@o0.ingest.sentry.io/0',
    defaultIntegrations: false,
    beforeSend: (event) => {
      sent.push(event);
      return null;
    },
  });
});
beforeEach(() => {
  sent.length = 0;
});

/** An error whose message quotes the text it failed on, on more than one line. */
function failure(): Error {
  const error = new TypeError(`Cannot draw "${TITLE}"\n    at ${BODY} (x.js:1:2)\n${BODY}`);
  return error;
}

describe('the report of a notification row that cannot be drawn', () => {
  it('holds none of the notification text, in the error or in the trail before it', async () => {
    // What React logs for a caught error, as the console trail records it.
    Sentry.addBreadcrumb({ category: 'console', level: 'error', message: failure().message });
    Sentry.addBreadcrumb({ category: 'console', message: `${TITLE}: ${BODY}` });

    reportFailedRow(failure(), notification);
    await Sentry.flush(2000);

    expect(sent).toHaveLength(1);
    const text = JSON.stringify(sent[0]);
    expect(text).not.toContain(TITLE);
    expect(text).not.toContain(BODY);
    expect(text).not.toContain('Cannot draw');
  });

  it('says which notification and what kind of failure', async () => {
    reportFailedRow(failure(), notification);
    await Sentry.flush(2000);

    const event = sent[0] as {
      extra?: Record<string, unknown>;
      breadcrumbs?: unknown[];
      exception?: { values?: { type?: string; value?: string }[] };
    };
    expect(event.extra).toMatchObject({ notificationId: '41', eventType: 'flow.task.commented' });
    expect(event.breadcrumbs ?? []).toEqual([]);
    expect(event.exception?.values).toHaveLength(1);
    expect(event.exception?.values?.[0]).toMatchObject({
      type: 'TypeError',
      value: 'A notification row could not be drawn',
    });
  });

  it('leaves the trail in place for other reports', async () => {
    Sentry.addBreadcrumb({ category: 'navigation', message: 'opened the inbox' });
    reportFailedRow(failure(), notification);
    Sentry.captureException(new Error('Something else'));
    await Sentry.flush(2000);

    const other = sent[1] as { breadcrumbs?: { message?: string }[] };
    expect(other.breadcrumbs?.map((crumb) => crumb.message)).toContain('opened the inbox');
  });
});
