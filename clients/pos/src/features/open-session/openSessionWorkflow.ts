import type { OpenSessionRequest } from '@voxire/voxie/pos/session/v1/types';
import { positiveInteger } from '../close-session/closeSessionWorkflow';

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
  locationId: number | null;
  staffId: string | null;
  openSession: (payload: OpenSessionRequest) => Promise<unknown>;
  resolveSessionId: () => Promise<number>;
  openDrawer: (openingFloat: number) => void;
}

export type OpenRegisterSessionResult =
  | { status: 'opened'; openingFloat: number }
  | { status: 'already_open' };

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
  locationId,
  staffId,
  openSession,
  resolveSessionId,
  openDrawer,
}: OpenRegisterSessionParams): Promise<OpenRegisterSessionResult> {
  const openingFloat = parseOpeningFloat(floatInput);
  const location = positiveInteger(locationId);
  const staff = positiveInteger(staffId);
  if (location == null || staff == null) {
    throw new OpenRegisterInputError(
      'Select a location and sign in before opening the register.',
      'openSession.errors.notSignedIn'
    );
  }

  try {
    await openSession({
      locationId: String(location),
      staffId: String(staff),
      openingFloat,
    });
  } catch (error) {
    // The server allows one open session per staff member. If one is already
    // there the register is usable, and the local drawer keeps its movements.
    try {
      await resolveSessionId();
    } catch {
      throw error;
    }
    return { status: 'already_open' };
  }

  openDrawer(openingFloat);
  return { status: 'opened', openingFloat };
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
