import { getOneKitErrorMessage } from '@voxire/api';

/** The part of i18next's `t` this needs; POS does not depend on i18next directly. */
type Translate = (key: string) => string;

/**
 * An error the cashier caused and can fix, carrying the translation key of
 * what to show them. The English message stays for logs and for code that
 * matches on it.
 */
export class TranslatableError extends Error {
  constructor(
    message: string,
    readonly key: string
  ) {
    super(message);
    this.name = 'TranslatableError';
  }
}

/**
 * Server refusals a cashier can meet at the till, by their exact English
 * message: the PIN user's own POS settings, or a PIN with no place here.
 */
const SERVER_REFUSALS = new Map<string, string>([
  ['Your POS settings do not allow voids', 'pinSettings.noVoids'],
  ['Your POS settings do not allow refunds', 'pinSettings.noRefunds'],
  ['You cannot apply discounts', 'pinSettings.noDiscounts'],
  ['Discount exceeds your allowed limit', 'pinSettings.overLimit'],
  ['Your discount limit is 0', 'pinSettings.zeroLimit'],
  ['Your PIN is not set up at this location', 'pinSettings.notHere'],
  ['PIN sign-in has expired: enter your PIN again', 'pinSettings.signInAgain'],
  ['Invalid PIN sign-in', 'pinSettings.signInAgain'],
]);

/** The server's own text. The shared client throws a plain object, not an Error. */
export function serverText(error: unknown): string {
  const text = getOneKitErrorMessage(error, '');
  if (text || !error || typeof error !== 'object' || !('message' in error)) return text;
  return typeof error.message === 'string' ? error.message : '';
}

/** The translation key of a known server refusal, or undefined for any other error. */
export function refusalKey(error: unknown): string | undefined {
  return SERVER_REFUSALS.get(serverText(error));
}

/** The translated text of a known server refusal, or undefined for any other error. */
export function refusalText(error: unknown, t: Translate): string | undefined {
  const key = refusalKey(error);
  return key ? t(key) : undefined;
}

/**
 * What to show for a failed action: the translated text of a
 * TranslatableError or of a known server refusal, else the error's own
 * message (a server's message is shown as sent), else the fallback key.
 */
export function errorText(error: unknown, t: Translate, fallbackKey: string): string {
  if (error instanceof TranslatableError) return t(error.key);
  const refusal = refusalText(error, t);
  if (refusal) return refusal;
  if (error instanceof Error && error.message) return error.message;
  return t(fallbackKey);
}
