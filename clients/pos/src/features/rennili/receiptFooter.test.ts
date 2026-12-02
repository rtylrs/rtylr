import { describe, expect, it } from 'vitest';
import { withRenniliFooter } from './receiptFooter';

const URL = 'https://rennili.rtylr.com/t/AbCdEfGhIjKlMnOpQrStUvWxYz012345';
const bytes = (text: string) => new TextEncoder().encode(text).length;

describe('withRenniliFooter', () => {
  it('leaves the footer alone when the order has no Rennili link', () => {
    expect(withRenniliFooter('See you soon', null)).toBe('See you soon');
    expect(withRenniliFooter(undefined, null)).toBeUndefined();
  });

  it('prints the caption and the link under the venue footer', () => {
    expect(withRenniliFooter('See you soon', URL)).toBe(
      'See you soon\n\nGet a ring when your order is ready:\nrennili.rtylr.com/t/AbCdEfGhIjKlMnOpQrStUvWxYz012345',
    );
  });

  it('keeps the default thanks when the venue set no footer', () => {
    expect(withRenniliFooter(undefined, URL)?.startsWith('Thank you for your visit!\n\n')).toBe(true);
  });

  // The native printer refuses a footer over 200 bytes and the whole receipt
  // with it.
  it('shortens a long venue footer so the receipt still prints', () => {
    const footer = withRenniliFooter('شكراً لزيارتكم '.repeat(20), URL)!;

    expect(bytes(footer)).toBeLessThanOrEqual(200);
    expect(footer.endsWith('rennili.rtylr.com/t/AbCdEfGhIjKlMnOpQrStUvWxYz012345')).toBe(true);
  });
});
