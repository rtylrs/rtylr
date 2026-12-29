import type { OpenSessionRequest, OpenSessionResponse } from '@voxire/voxie/pos/session/v1/types';
import { useRegisterSessionStore } from '../../shared/stores/registerSessionStore';
import {
  CloseIdentityError, hasUnresolvedClose, lostDrawerConnection, positiveInteger, readCurrentSession,
} from '../close-session/closeSessionWorkflow';
import { adoptDrawer, beginRegisterRequest, blockDrawer } from './registerDiscovery';

// The message stays English for logs; `key` is what the screen shows.
export class OpenRegisterInputError extends Error {
  constructor(
    message: string,
    readonly key: string
  ) {
    super(message);
    this.name = 'OpenRegisterInputError';
  }
}

interface OpenRegisterSessionParams {
  floatInput: string;
  openSession: (payload: OpenSessionRequest) => Promise<OpenSessionResponse>;
  mounted?: () => boolean;
}

/** The message about a drawer that was already open; it speaks to one person. */
export const ALREADY_OPEN_TOAST = 'drawer-already-open';

export type OpenRegisterSessionResult =
  | { status: 'opened'; openingFloat: number }
  | {
      status: 'already_open';
      openedAt?: string;
      /** The server refused this open. An earlier one, unanswered, may still have saved the float. */
      refused: boolean;
    };

// A blank field means an empty drawer, the common case for a card-only till.
export function parseOpeningFloat(input: string): number {
  const trimmed = input.trim();
  if (!trimmed) return 0;
  const amount = Number(trimmed);
  if (!Number.isFinite(amount) || amount < 0) {
    throw new OpenRegisterInputError(
      'Enter a valid opening float.',
      'openSession.errors.invalidFloat'
    );
  }
  return amount;
}

export async function openRegisterSession({
  floatInput,
  openSession,
  mounted = () => true,
}: OpenRegisterSessionParams): Promise<OpenRegisterSessionResult> {
  const openingFloat = parseOpeningFloat(floatInput);
  const { owner, current, stop } = beginRegisterRequest();
  const verify = () => {
    if (!mounted() || !current() || useRegisterSessionStore.getState().status !== 'none' ||
        hasUnresolvedClose(null)) throw new CloseIdentityError();
  };
  try {
    if (!owner?.locationId || !positiveInteger(owner.accountId)) {
      throw new OpenRegisterInputError(
        'Select a location and sign in before opening the register.',
        'openSession.errors.notSignedIn'
      );
    }
    verify();
    let response: OpenSessionResponse | undefined;
    let refused = false;
    try {
      response = await openSession({
        locationId: String(owner.locationId),
        staffId: owner.accountId,
        openingFloat,
      });
    } catch (error) {
      refused = Boolean(
        error && typeof error === 'object' && 'statusCode' in error && error.statusCode === 409
      );
      if (!refused && !lostDrawerConnection(error)) throw error;
    }
    verify();
    const id = positiveInteger(response?.sessionId);
    if (id && Number.isSafeInteger(id) && response?.sessionId === String(id)) {
      adoptDrawer({ ...owner, sessionId: id }, openingFloat);
      return { status: 'opened', openingFloat };
    }
    const recovered = await readCurrentSession();
    verify();
    if (!recovered || recovered.locationId !== owner.locationId) {
      // The register gate then says where the drawer is; no retry from here can open one.
      if (recovered?.locationId) blockDrawer(recovered.locationId);
      throw new CloseIdentityError();
    }
    adoptDrawer({ ...owner, sessionId: recovered.id }, undefined, false, recovered.openedAt);
    return { status: 'already_open', refused, openedAt: recovered.openedAt };
  } finally {
    stop();
  }
}

/** The translation key for why the register did not open. */
export function openRegisterErrorKey(error: unknown): string {
  if (error instanceof OpenRegisterInputError) return error.key;
  const status =
    error && typeof error === 'object' && 'statusCode' in error
      ? (error as { statusCode?: unknown }).statusCode
      : undefined;
  if (status === 403) {
    return 'openSession.errors.noPermission';
  }
  return 'openSession.errors.openFailed';
}
