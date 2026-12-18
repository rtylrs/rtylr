import { hasBusinessMismatch, resolveTenantBusinessId } from '@voxire/api';

/**
 * Returns the business id eligible to drain offline queues, or null when the
 * token's business is unknown or a business mismatch has been detected.
 */
export function getActiveDrainBusinessId(): string | null {
  if (hasBusinessMismatch()) return null;
  return resolveTenantBusinessId();
}

/**
 * An entry may be drained only when the current token's business is known and
 * matches the entry's recorded originating business. Records belonging to
 * another business (or missing attribution) are left untouched in storage.
 */
export function entryMatchesActiveBusiness(
  entryBusinessId: string | null | undefined,
  activeBusinessId: string | null
): boolean {
  if (!activeBusinessId) return false;
  if (typeof entryBusinessId !== 'string') return false;
  const trimmed = entryBusinessId.trim();
  return trimmed !== '' && trimmed === activeBusinessId;
}
