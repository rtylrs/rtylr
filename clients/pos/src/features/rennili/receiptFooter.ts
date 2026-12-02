// The native printer rejects a footer longer than this many bytes, and a
// rejected footer fails the whole print.
const MAX_FOOTER_BYTES = 200;
const DEFAULT_FOOTER = 'Thank you for your visit!';
const PRINTED_CAPTION = 'Get a ring when your order is ready:';

const encoder = new TextEncoder();
const byteLength = (text: string): number => encoder.encode(text).length;

/**
 * Adds the Rennili link to a printed receipt's footer. The ESC/POS path has
 * no QR command, so paper carries the link as text; the venue's own footer is
 * shortened when both do not fit.
 */
export function withRenniliFooter(
  footer: string | undefined,
  renniliUrl: string | null,
): string | undefined {
  if (!renniliUrl) return footer;
  const rennili = `${PRINTED_CAPTION}\n${renniliUrl.replace(/^https?:\/\//, '')}`;
  const budget = MAX_FOOTER_BYTES - byteLength(rennili) - 2;
  const chars = Array.from(footer?.trim() || DEFAULT_FOOTER);
  while (chars.length > 0 && byteLength(chars.join('')) > budget) chars.pop();
  const venue = chars.join('').trim();
  return venue ? `${venue}\n\n${rennili}` : rennili;
}
