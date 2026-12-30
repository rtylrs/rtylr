import type React from 'react';
import { Sentry } from '@voxire/observability';

type CaptureException = (
  error: Error,
  context: {
    contexts: {
      react: {
        componentStack?: string | null;
      };
    };
    tags: {
      surface: 'react-error-boundary';
    };
  }
) => unknown;

/** A refusal whose reason the cashier is not shown, so that it is not lost. */
export function reportPaymentRefusal(stage: string, status: number, reason: string): void {
  // A proxy may answer with a whole page.
  Sentry.captureMessage(`Till payment refused: ${reason.slice(0, 200) || 'no reason given'}`, {
    level: 'warning',
    tags: { surface: 'payment', stage, status },
  });
}

export function reportReactError(
  error: Error,
  info: React.ErrorInfo,
  captureException: CaptureException = Sentry.captureException
): void {
  captureException(error, {
    contexts: {
      react: {
        componentStack: info.componentStack,
      },
    },
    tags: {
      surface: 'react-error-boundary',
    },
  });
}
