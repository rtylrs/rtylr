import { describe, expect, it, vi } from 'vitest';
import { Sentry } from '@voxire/observability';
import { reportPaymentRefusal, reportReactError } from './appErrors';

vi.mock('@voxire/observability', () => ({ Sentry: { captureException: vi.fn(), captureMessage: vi.fn() } }));

describe('reportPaymentRefusal', () => {
  it('sends the reason, and not a whole page a proxy answered with', () => {
    reportPaymentRefusal('payment.failed.paymentRefused', 400, 'x'.repeat(5000));
    expect(Sentry.captureMessage).toHaveBeenCalledExactlyOnceWith(`Till payment refused: ${'x'.repeat(200)}`, {
      level: 'warning',
      tags: { surface: 'payment', stage: 'payment.failed.paymentRefused', status: 400 },
    });
  });
});

describe('reportReactError', () => {
  it('captures React boundary errors with component stack metadata', () => {
    const captureException = vi.fn();
    const error = new Error('render failed');

    reportReactError(
      error,
      {
        componentStack: '\n    at CheckoutScreen',
      },
      captureException
    );

    expect(captureException).toHaveBeenCalledWith(error, {
      contexts: {
        react: {
          componentStack: '\n    at CheckoutScreen',
        },
      },
      tags: {
        surface: 'react-error-boundary',
      },
    });
  });
});
