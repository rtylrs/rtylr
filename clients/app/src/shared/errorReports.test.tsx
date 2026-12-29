import { act } from 'react';
import { createRoot } from 'react-dom/client';
import { afterEach, expect, it, vi } from 'vitest';
import { ErrorBoundary } from '@voxire/ui';
import { createSentryOptions, Sentry } from '../../../packages/observability/src/sentry';

const TYPED = 'Basma owes 40 dollars';

function Row(): never {
  throw new RangeError(`Cannot draw ${TYPED}`);
}

afterEach(() => {
  vi.unstubAllGlobals();
  vi.restoreAllMocks();
});

it('keeps typed text from a caught render error out of a later report', async () => {
  const sent: string[] = [];
  vi.stubGlobal(
    'fetch',
    vi.fn(async (_: RequestInfo | URL, init?: RequestInit) => {
      sent.push(String(init?.body));
      return new Response('{}', { status: 200 });
    })
  );
  vi.spyOn(console, 'error').mockImplementation(() => undefined);
  Sentry.init(
    createSentryOptions({ app: 'portal' }, 'https://public@errors.example.com/1', 'test')
  );

  const root = createRoot(document.createElement('div'));
  await act(async () =>
    root.render(
      <ErrorBoundary>
        <Row />
      </ErrorBoundary>
    )
  );
  Sentry.captureException(new Error('Later and unrelated'));
  await Sentry.flush(2000);

  const report = sent.join('\n');
  expect(report).toContain('"category":"console"');
  expect(report).toContain('RangeError');
  expect(report).not.toContain('Basma');
  await act(async () => root.unmount());
  await Sentry.close();
});
