import { renderHook } from '@testing-library/react';
import path from 'node:path';
import i18next from 'i18next';
import { beforeAll, beforeEach, describe, expect, it, vi } from 'vitest';

const flags = vi.hoisted(() => ({ on: new Set<string>() }));

vi.mock('@voxire/config', async (importOriginal) => ({
  ...(await importOriginal<typeof import('@voxire/config')>()),
  useFeatureFlag: (flag: string): boolean => flags.on.has(flag),
}));

import { FLAG_KEYS, FLAG_PROD_DEFAULTS } from '@voxire/config';
import { describePlace } from '../features/caret/portalPlaces';
import { createEffectiveAccess } from '../../test/effectiveAccess';
import { initTestI18nFrom } from '../../test/i18nTestInstance';
import { getPortalCommands } from './command-palette/commands';
import { rawNavItems, settingsNavItems, useFlagShownItems, useNavFlags } from './navigation';

const owner = { effectiveAccess: createEffectiveAccess('pos', { isOwner: true }) };
const navFlags = (): ReturnType<typeof useNavFlags> =>
  renderHook(() => useNavFlags()).result.current;

const paletteHas = (path: string): boolean =>
  getPortalCommands(owner, i18next.t, false, navFlags()).some(
    (command) => 'path' in command.destination && command.destination.path === path
  );

const caretSidebar = (): string[] =>
  describePlace('/settings/general', i18next.t, navFlags()).items.map((item) => item.key);

const paths = (): string[] =>
  renderHook(() => useFlagShownItems(settingsNavItems)).result.current.map((item) => item.path);

beforeAll(() => initTestI18nFrom(path.resolve(import.meta.dirname, '../locales'), 'en'));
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

  it('show the Register types page only while the business has the POS flag', () => {
    expect(paths()).not.toContain('/settings/register-types');
    expect(paletteHas('/settings/register-types')).toBe(false);
    flags.on.add(FLAG_KEYS.APP_POS_REGISTER);
    expect(paths()).toContain('/settings/register-types');
    expect(paletteHas('/settings/register-types')).toBe(true);
  });

  it('show the History flags page only while the business has the POS flag', () => {
    expect(paths()).not.toContain('/settings/history-flags');
    expect(paletteHas('/settings/history-flags')).toBe(false);
    flags.on.add(FLAG_KEYS.APP_POS_REGISTER);
    expect(paths()).toContain('/settings/history-flags');
    expect(paletteHas('/settings/history-flags')).toBe(true);
  });

  it('show the till History only while the business has the POS flag', () => {
    const home = (): string[] =>
      renderHook(() => useFlagShownItems(rawNavItems)).result.current.map((item) => item.path);
    const caretHome = (): string[] =>
      describePlace('/team', i18next.t, navFlags()).items.map((item) => item.key);
    expect(home()).not.toContain('/audit/till');
    expect(caretHome()).not.toContain('tillHistory');
    expect(paletteHas('/audit/till')).toBe(false);
    expect(paletteHas('/audit')).toBe(true);
    flags.on.add(FLAG_KEYS.APP_POS_REGISTER);
    expect(home()).toContain('/audit/till');
    expect(caretHome()).toContain('tillHistory');
    expect(paletteHas('/audit/till')).toBe(true);
  });

  it('keep the command palette and Caret page cards in step with the flag', () => {
    expect(paletteHas('/settings/general')).toBe(true);
    expect(paletteHas('/settings/currencies')).toBe(false);
    expect(caretSidebar()).toContain('general');
    expect(caretSidebar()).not.toContain('currencies');

    flags.on.add(FLAG_KEYS.APP_POS_REGISTER);
    expect(paletteHas('/settings/currencies')).toBe(true);
    expect(caretSidebar()).toContain('currencies');
  });

  it('keeps /insights/register hidden in the command palette while the POS flag is off', () => {
    expect(paletteHas('/insights/register')).toBe(false);
    flags.on.add(FLAG_KEYS.APP_POS_REGISTER);
    expect(paletteHas('/insights/register')).toBe(true);
  });
});
