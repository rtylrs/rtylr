import { getOneKitErrorMessage } from '@voxire/api';

/** The message for each code the API sends when it refuses to start or end a break. */
const BREAK_REFUSALS: Record<string, string> = {
  not_clocked_in: 'hrErrors.breakRefused.notClockedIn',
  no_employee_profile: 'hrErrors.breakRefused.noEmployeeProfile',
  break_in_progress: 'hrErrors.breakRefused.inProgress',
  break_already_ended: 'hrErrors.breakRefused.alreadyEnded',
  break_not_found: 'hrErrors.breakRefused.notFound',
};

/** The refusal code in the response body the HR transport kept on the error. */
function refusalCode(error: unknown): string | undefined {
  if (!error || typeof error !== 'object' || !('cause' in error)) return undefined;
  const { cause } = error;
  if (!cause || typeof cause !== 'object' || !('response' in cause)) return undefined;
  const { response } = cause;
  if (!response || typeof response !== 'object' || !('data' in response)) return undefined;
  const { data } = response;
  if (!data || typeof data !== 'object' || !('code' in data)) return undefined;
  return typeof data.code === 'string' ? data.code : undefined;
}

function isForbidden(error: unknown): boolean {
  return !!error && typeof error === 'object' && 'status' in error && error.status === 403;
}

export function breakErrorMessage(
  error: unknown,
  t: (key: string) => string,
  fallbackKey: string
): string {
  const code = refusalCode(error);
  const key = code ? BREAK_REFUSALS[code] : undefined;
  if (key) return t(key);
  if (isForbidden(error)) return t('hrErrors.breakRefused.forbidden');
  return getOneKitErrorMessage(error, t(fallbackKey));
}
