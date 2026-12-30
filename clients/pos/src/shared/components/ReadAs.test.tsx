import { cleanup, render, screen } from '@testing-library/react';
import { afterEach, describe, expect, it } from 'vitest';
import ReadAs from './ReadAs';

afterEach(cleanup);

describe('ReadAs', () => {
  // An Arabic unit name forced left to right puts its own number beside the
  // value: "1.125 24". An Arabic name can be sold from an English till too.
  it.each([
    ['rtl', 'كرتونة كبيرة من 24 عبوة زجاجية'],
    ['ltr', 'كرتونة كبيرة من 24 عبوة زجاجية'],
    ['rtl', 'large carton of 24 bottles'],
    ['ltr', 'large carton of 24 bottles'],
    ['rtl', 'USD'],
  ])('keeps only the number left to right on a till that reads %s, for %s', (dir, unit) => {
    render(
      <div dir={dir}>
        <ReadAs id="read" typed="1.125" value={1.125} unit={unit} />
      </div>,
    );
    const line = screen.getByRole('status');
    expect(line.textContent).toBe(`= 1.125 ${unit}`);

    const forced = [...line.querySelectorAll('[dir]')];
    expect(forced.map((el) => el.textContent)).toEqual(['= 1.125']);
    // The line itself follows the unit name, so a currency still reads "= 1.125 USD".
    const whole = line.firstElementChild;
    expect(whole?.tagName).toBe('BDI');
    expect(whole?.textContent).toBe(line.textContent);
    expect([...(whole?.childNodes ?? [])].some((node) => node.nodeType === Node.TEXT_NODE && node.textContent === unit)).toBe(true);
  });
});
