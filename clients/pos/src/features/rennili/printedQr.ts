/** Printed above the receipt QR; the native receipt builder prints the same line. */
export const PRINTED_QR_CAPTION = 'Scan for a ring when your order is ready';

/** Printed small under the QR, for printers that cannot draw one. */
export function printedRenniliLink(url: string): string {
  return url.replace(/^https:\/\//, '');
}
