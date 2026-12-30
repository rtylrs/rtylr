import fs from 'node:fs';
import path from 'node:path';
import i18next from 'i18next';
import { renderHook } from '@testing-library/react';
import { describe, expect, it } from 'vitest';
import {
  CODED_VALUES,
  HISTORY_GROUPS,
  NAMED_SETTINGS,
  RECORD_FIELDS,
  REVIEWED_KEYS,
  type HistoryLine,
} from '@voxire/utils/pos-history';
import { initTestI18nFrom } from '../../../../test/i18nTestInstance';
import { recordText } from './exportReport';
import { shownAmount, toTillLine } from './tillLine';
import { useTillWords } from './tillWords';

type Words = { [key: string]: string | Words };
const locales = path.resolve(import.meta.dirname, '../../../locales');
const read = (file: string): Words => JSON.parse(fs.readFileSync(file, 'utf8')) as Words;
const portal = (lang: string, file: string): Words =>
  read(path.join(locales, lang, `${file}.json`));
const till = (lang: string): Words =>
  read(
    path.resolve(import.meta.dirname, `../../../../../pos/src/locales/${lang}/translation.json`)
  );

/** Every string of a tree by its dotted key. */
function flat(tree: Words, prefix = ''): Map<string, string> {
  return new Map(
    Object.entries(tree).flatMap(([key, value]): [string, string][] =>
      typeof value === 'string'
        ? [[`${prefix}${key}`, value]]
        : [...flat(value, `${prefix}${key}.`)]
    )
  );
}

// What only the till's own screen says.
const TILL_ONLY =
  /^(day|thisRegister|allRegisters|noRegister|selectLine|loading|everyone|empty|title|scope\..+)$/;

export function line(over: Partial<HistoryLine>): HistoryLine {
  return {
    id: '1',
    action: 'register.entry.recorded',
    entityType: 'register_entry',
    entityId: null,
    locationId: '3',
    terminalId: null,
    employeeId: '42',
    employeeName: 'Rania',
    reason: null,
    note: null,
    before: null,
    after: null,
    correctsId: null,
    createdAt: '2026-12-14T08:00:00Z',
    ...over,
  };
}

describe.each(['en', 'ar', 'fr'])('the Portal words of a till line in %s', (lang) => {
  const words = async () => {
    await initTestI18nFrom(locales, lang);
    return renderHook(() => useTillWords()).result.current;
  };
  const none = { locations: new Map<string, string>(), registers: new Map<string, string>() };

  it('are the till’s own words', () => {
    const own = flat(portal(lang, 'posHistory'));
    const missing = [...flat(till(lang).history as Words)].filter(
      ([key, text]) => !TILL_ONLY.test(key) && own.get(key) !== text
    );
    expect(missing).toEqual([]);
  });

  it('name every field, code, kind and setting a line can carry', () => {
    const own = flat(portal(lang, 'posHistory'));
    const keys = [
      ...RECORD_FIELDS.map((field) => `fields.${field}`),
      ...HISTORY_GROUPS.map((group) => `groups.${group}`),
      ...NAMED_SETTINGS.map((name) => `settings.${name}`),
      ...Object.entries(CODED_VALUES).flatMap(([field, codes]) =>
        (codes ?? []).map((code) => `values.${field === 'flag' ? 'rate_flag' : field}.${code}`)
      ),
    ];
    expect(keys.filter((key) => !own.has(key))).toEqual([]);
  });

  it('name a reviewed entry of every type, and every flag, in both apps', () => {
    const keys = [
      ...Object.values(REVIEWED_KEYS),
      'safeFlags.safe_below_zero',
      'billFlags.bill_without_supplier',
    ];
    for (const own of [flat(portal(lang, 'posHistory')), flat(till(lang).history as Words)])
      expect(keys.filter((key) => !own.has(key))).toEqual([]);
  });

  it('name reasons as the till does', async () => {
    const say = await words();
    const reasons = till(lang).reasons as Words;
    for (const list of [
      'void',
      'refund',
      'discount',
      'cash',
      'waste',
      'staff_meal',
      'correction',
    ] as const)
      for (const [code, text] of Object.entries(reasons[list] as Words))
        expect(say.reason(list, code)).toBe(text);
    expect(say.reason('void', 'other')).toBe(reasons.other);
    expect(say.reason('void', 'Spilled by accident.')).toBeNull();
    expect(say.reason('void', 'unknown_code')).toBeNull();
  });

  it('name the reason of a rejected entry, and keep one written in words', async () => {
    const say = await words();
    const named = (till(lang).reasons as { correction: Words }).correction.wrong_amount;
    const shown = (reason: string) =>
      toTillLine(
        line({
          action: 'register.entry.reviewed',
          reason,
          after: { type: 'expense', review_status: 'rejected' },
        }),
        none,
        say
      ).reason;
    expect(shown('wrong_amount')).toBe(named);
    expect(shown('wrong_amount: Typed 25')).toBe(`${named}: Typed 25`);
    for (const text of [
      'أُدخل بالخطأ',
      'Wrong amount: Typed 25',
      'Wrong till',
      'unknown: Typed 25',
    ])
      expect(shown(text)).toBe(text);
  });

  it('never show a code for an event, a setting or a reason they do not know', async () => {
    const say = await words();
    const unknown = toTillLine(
      line({ action: 'robot.arm.moved', after: { settings: ['a_new_setting'] } }),
      none,
      say
    );
    expect(unknown.event).toBe(i18next.t('posHistory.otherEvent'));
    expect(unknown.about).toBe(i18next.t('posHistory.settings.other'));
    const flagged = toTillLine(
      line({ action: 'history.flagged', reason: 'short_close', after: { rule: 'short_close' } }),
      none,
      say
    );
    const text = [unknown, flagged].flatMap((item) => [
      item.event,
      item.about,
      item.reason,
      ...item.marks,
      recordText(item, say),
    ]);
    expect(text.join(' ')).not.toMatch(/[a-z]_[a-z]|posHistory|undefined/);
  });
});

describe('amounts', () => {
  it('keep their own currency, and stay bare without one', async () => {
    await initTestI18nFrom(locales, 'en');
    const say = renderHook(() => useTillWords()).result.current;
    const none = { locations: new Map<string, string>(), registers: new Map<string, string>() };
    const shown = (after: Record<string, unknown>) =>
      shownAmount(toTillLine(line({ after }), none, say));
    expect(shown({ type: 'cash_out', amount: '18.00', currency: 'USD' })).toBe('\u2212$18.00');
    expect(shown({ type: 'cash_in', amount: '1.250', currency: 'KWD' })).toMatch(/^\+KWD\s1\.250$/);
    expect(shown({ type: 'cash_in', amount: '7' })).toBe('+7');
    expect(shown({ type: 'cash_in' })).toBeNull();
  });
});
