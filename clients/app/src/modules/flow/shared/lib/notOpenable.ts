/**
 * A refusal or a missing item both mean the caller cannot open it, so either
 * reads as "not found". Anything else is a failed load the user can retry.
 */
export function isNotOpenable(error: unknown): boolean {
  if (!error || typeof error !== 'object') return false;
  const candidate = error as {
    statusCode?: unknown;
    status?: unknown;
    response?: { status?: unknown };
  };
  const status = candidate.statusCode ?? candidate.status ?? candidate.response?.status;
  return status === 403 || status === 404;
}
