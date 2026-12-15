import { setRequestHeaderProvider, type OutgoingRequest } from '@voxire/api';
import { useEmployeeSessionStore } from '../../stores/employeeSessionStore';

/** The header that names the PIN employee acting at the till. */
export const OPERATOR_TOKEN_HEADER = 'X-POS-Operator-Token';

/**
 * Whether a request changes an order: a void, refund, discount, split, move
 * or reopen. The server writes each to the History under the employee whose
 * PIN token the request carries.
 */
export function changesAnOrder(request: OutgoingRequest): boolean {
  return (
    request.method !== 'GET' && request.method !== 'HEAD' && request.path.startsWith('/pos/orders')
  );
}

/** The PIN employee's token as a header, or nothing when no one signed in with a PIN. */
export function operatorTokenHeader(): Record<string, string> | undefined {
  const token = useEmployeeSessionStore.getState().employee?.operatorToken;
  return token ? { [OPERATOR_TOKEN_HEADER]: token } : undefined;
}

/**
 * Sends the PIN employee's token on every order change, so the History names
 * who made it. Other requests are left alone: some Register reads check the
 * PIN employee's own access whenever the token is present.
 */
export function sendOperatorTokenOnOrderChanges(): void {
  setRequestHeaderProvider('pos', (request) =>
    changesAnOrder(request) ? operatorTokenHeader() : undefined
  );
}
