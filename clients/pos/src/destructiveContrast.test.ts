import fs from 'node:fs';
import path from 'node:path';
import { contrastRatio } from '@voxire/utils';
import { describe, expect, it } from 'vitest';
import { POS_THEME_OPTIONS } from './shared/stores/themeStore';

/**
 * 22 POS files used `destructive` classes while no stylesheet defined the
 * colour, so red buttons had no background and error text looked like any other
 * text. Each theme now has a red for fills and a red for text, and both are
 * measured here on the surfaces the till puts them on.
 */
const CSS = fs.readFileSync(path.resolve(__dirname, 'globals.css'), 'utf8');
const AA = 4.5;

const token = (theme: string, name: string): string => {
  const block = CSS.match(new RegExp(`\\[data-theme='${theme}'\\] \\{([^}]*)\\}`))?.[1] ?? '';
  const value = block.match(new RegExp(`--${name}:\\s*(#[0-9a-f]{6});`))?.[1];
  if (!value) throw new Error(`--${name} is missing from the ${theme} theme`);
  return value;
};

/** `top` painted at `alpha` over `under`, as `bg-destructive/15` does. */
const over = (top: string, alpha: number, under: string): string => {
  const channel = (hex: string, at: number) => parseInt(hex.slice(at, at + 2), 16);
  return `#${[1, 3, 5]
    .map((at) => Math.round(channel(top, at) * alpha + channel(under, at) * (1 - alpha)))
    .map((value) => value.toString(16).padStart(2, '0'))
    .join('')}`;
};

describe('the destructive colour', () => {
  it('is exposed to Tailwind for fills and for text', () => {
    expect(CSS).toContain('--color-destructive: var(--pos-destructive);');
    expect(CSS).toContain('--text-color-destructive: var(--pos-destructive-text);');
  });

  it.each(POS_THEME_OPTIONS.map((option) => option.value))('is readable in the %s theme', (theme) => {
    const fill = token(theme, 'pos-destructive');
    const text = token(theme, 'pos-destructive-text');

    for (const surface of [token(theme, 'pos-bg'), token(theme, 'pos-card')]) {
      // White label on a solid button, and on `bg-destructive/90`.
      expect(contrastRatio('#ffffff', fill)).toBeGreaterThanOrEqual(AA);
      expect(contrastRatio('#ffffff', over(fill, 0.9, surface))).toBeGreaterThanOrEqual(AA);
      // Red text on the plain surface and on the tints used behind it.
      for (const alpha of [0, 0.1, 0.15, 0.25]) {
        expect(contrastRatio(text, over(fill, alpha, surface))).toBeGreaterThanOrEqual(AA);
      }
    }
  });
});
