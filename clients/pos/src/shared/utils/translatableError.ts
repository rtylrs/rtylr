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
 * What to show for a failed action: the translated text of a
 * TranslatableError, else the error's own message (a server's message is
 * shown as sent), else the fallback key.
 */
export function errorText(error: unknown, t: Translate, fallbackKey: string): string {
  if (error instanceof TranslatableError) return t(error.key);
  if (error instanceof Error && error.message) return error.message;
  return t(fallbackKey);
}
