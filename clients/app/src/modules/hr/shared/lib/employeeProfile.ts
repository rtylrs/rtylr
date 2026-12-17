/** The server answers 404 when the account has no employee record. */
export function isEmployeeProfileMissingError(error: unknown): boolean {
  if (!error || typeof error !== 'object') return false;
  const record = error as { status?: unknown; statusCode?: unknown };
  return record.status === 404 || record.statusCode === 404;
}
