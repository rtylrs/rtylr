import { describe, expect, it } from 'vitest';
import { createEffectiveAccess } from '../../../../test/effectiveAccess';
import { defaultFilters } from './filters';
import { filtersFromSearch, tillHistoryLink, tillHistorySearchSchema } from './search';

const days = { from: '2026-12-01', to: '2026-12-15' };
const VIEW = 'pos:history:view' as const;
const owner = createEffectiveAccess('pos', { isOwner: true });
const manager = createEffectiveAccess('pos', { permissions: [VIEW] });
manager.apps[0].permissionScopes[VIEW] = [{ scopeType: 'pos_location', scopeId: '2' }];
const cashier = createEffectiveAccess('pos', { permissions: ['pos:register:use'] });

describe('links to the till History', () => {
  it('drops what is not a day or a location', () => {
    expect(tillHistorySearchSchema.parse({ ...days, location: '2' })).toEqual({
      ...days,
      location: 2,
    });
    expect(
      tillHistorySearchSchema.parse({ from: '2026-02-30', to: 'soon', location: '-1' })
    ).toEqual({});
  });

  it('opens with the days and location of the link', () => {
    expect(filtersFromSearch({ ...days, location: 2 }, 'all')).toEqual({
      ...defaultFilters(),
      fromDay: days.from,
      toDay: days.to,
      locationId: '2',
    });
    expect(filtersFromSearch({}, 'all')).toEqual(defaultFilters());
  });

  it('keeps the usual days for half a range or one that runs backwards', () => {
    expect(filtersFromSearch({ from: days.from }, 'all')).toEqual(defaultFilters());
    expect(filtersFromSearch({ from: days.to, to: days.from }, 'all')).toEqual(defaultFilters());
  });

  it('never asks for a location the person may not read', () => {
    expect(filtersFromSearch({ location: 3 }, ['2']).locationId).toBe('');
    expect(filtersFromSearch({ location: 2 }, ['2']).locationId).toBe('2');
  });

  it('is offered only for lines the person may read', () => {
    const report = (locationId: string) => ({ ...days, locationId });
    expect(tillHistoryLink(owner, report(''))).toEqual(days);
    expect(tillHistoryLink(owner, report('3'))).toEqual({ ...days, location: 3 });
    expect(tillHistoryLink(manager, report('2'))).toEqual({ ...days, location: 2 });
    expect(tillHistoryLink(manager, report(''))).toEqual(days);
    expect(tillHistoryLink(manager, report('3'))).toBeNull();
    expect(tillHistoryLink(cashier, report('2'))).toBeNull();
    expect(tillHistoryLink(null, report(''))).toBeNull();
  });
});
