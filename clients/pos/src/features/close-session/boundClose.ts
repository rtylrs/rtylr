import { BUSINESS_ID_HEADER, createOneKitClient } from '@voxire/api';
import { SessionServiceClient } from '@voxire/voxie/pos/session/v1/client';
import {
  validateBoundCloseSessionRequest,
  validateCloseSessionResponse,
  type BoundCloseSessionRequest,
  type CloseSessionRequest,
  type CloseSessionResponse,
} from '@voxire/voxie/pos/session/v1/types';
import { UnsendableEntryError } from '../../shared/utils/errorClassify';
import { canRetryClose, sameCloseOperator, type CloseScope } from './closeIdentity';

const client = createOneKitClient(SessionServiceClient, 'pos');
export type BoundCloseMode = 'verified_current' | 'closed_only';

function acknowledged(response: CloseSessionResponse, mode: BoundCloseMode): boolean {
  if (
    validateCloseSessionResponse(response).length ||
    typeof response.message !== 'string' ||
    !response.message.trim() ||
    typeof response.replayed !== 'boolean' ||
    (mode === 'closed_only' && !response.replayed)
  )
    return false;
  // Blind results omit all amounts. Visible results omit a zero expected value
  // and leave counted and difference absent together for an uncounted currency.
  if (response.counts === undefined) return true;
  if (!response.counts?.length) return false;
  const seen = new Set<string>();
  return response.counts.every(({ currency, expected, counted, difference }, index) => {
    if (!currency?.trim() || seen.has(currency) || expected === null) return false;
    seen.add(currency);
    if (index > 0 && counted === undefined && difference === undefined) return true;
    return typeof counted === 'number' && counted >= 0 && typeof difference === 'number';
  });
}

/** The caller checks the original queue row and verifies the current drawer before a first close. */
export async function submitBoundClose(
  request: CloseSessionRequest,
  scope: CloseScope,
  mode: BoundCloseMode
): Promise<CloseSessionResponse> {
  const payload: BoundCloseSessionRequest = {
    id: request.id,
    closingFloat: request.closingFloat,
    counts: request.counts,
    mode,
    expectedStaffId: scope.accountId,
    locationless: scope.locationId === null,
    expectedLocationId: scope.locationId === null ? undefined : String(scope.locationId),
    terminalId: scope.terminalId === null ? undefined : String(scope.terminalId),
  };
  if (
    (mode !== 'verified_current' && mode !== 'closed_only') ||
    !Number.isSafeInteger(scope.sessionId) ||
    scope.sessionId < 1 ||
    request.id !== String(scope.sessionId) ||
    !/^[1-9]\d*$/.test(scope.businessId) ||
    (scope.kind === 'pin' &&
      (!Number.isSafeInteger(scope.locationId) ||
        scope.locationId < 1 ||
        !Number.isSafeInteger(scope.terminalId) ||
        scope.terminalId < 1)) ||
    !(mode === 'verified_current' ? canRetryClose(scope) : sameCloseOperator(scope)) ||
    validateBoundCloseSessionRequest(payload).length ||
    request.counts === null ||
    request.counts?.some((count) => !count.currency?.trim() || count.counted == null)
  )
    throw new UnsendableEntryError('Invalid close request or original register identity.');

  const response = await client.boundCloseSession(payload, {
    headers: { [BUSINESS_ID_HEADER]: scope.businessId },
  });
  // The close may have committed. Leave the original submission unresolved.
  if (!acknowledged(response, mode)) throw new Error('Missing or invalid close acknowledgement.');
  return response;
}
