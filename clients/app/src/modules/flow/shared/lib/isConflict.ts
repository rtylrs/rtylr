import { isBusinessMismatchResponse } from '@voxire/api';

/**
 * Whether the server refused a request because of what is already there
 * (HTTP 409). A 409 for a business that was switched in another tab is not
 * about the record: the prompt to reload the page answers that one.
 */
export function isConflict(error: unknown): boolean {
  if (typeof error !== 'object' || error === null) return false;
  const { status, body } = error as { status?: unknown; body?: unknown };
  return status === 409 && !isBusinessMismatchResponse(status, parsedBody(body));
}

function parsedBody(body: unknown): unknown {
  if (typeof body !== 'string') return body;
  try {
    return JSON.parse(body);
  } catch {
    return undefined;
  }
}
