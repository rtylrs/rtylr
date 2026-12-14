import { renderHook } from '@testing-library/react';
import { beforeEach, describe, expect, it, vi } from 'vitest';

const flags = vi.hoisted(() => ({ on: new Set<string>() }));

vi.mock('@voxire/config', async (importOriginal) => ({
  ...(await importOriginal<typeof import('@voxire/config')>()),
  useFeatureFlag: (flag: string): boolean => flags.on.has(flag),
}));

import { FLAG_KEYS, FLAG_PROD_DEFAULTS } from '@voxire/config';
import { settingsNavItems, useFlagShownItems } from './navigation';

const paths = (): string[] =>
  renderHook(() => useFlagShownItems(settingsNavItems)).result.current.map((item) => item.path);

beforeEach(() => flags.on.clear());

describe('flagged settings items', () => {
  it('hide the currencies page while the POS flag is off, its default', () => {
    expect(FLAG_PROD_DEFAULTS[FLAG_KEYS.APP_POS_REGISTER]).toBe(false);
    expect(paths()).not.toContain('/settings/currencies');
    expect(paths()).toContain('/settings/general');
  });

  it('show the currencies page once the business has the POS flag', () => {
    flags.on.add(FLAG_KEYS.APP_POS_REGISTER);
    expect(paths()).toContain('/settings/currencies');
  });
});
