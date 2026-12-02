import { describe, expect, it } from 'vitest';
import { buildBranchOverrideUpsert, parsePrepMinutes } from './branchOverride';

const stored = {
  menuItemId: '42',
  isVisible: true,
  hasPriceOverride: true,
  priceOverride: 5,
  displayOrder: 3,
  featuredBadge: 'New',
  dietaryTags: ['vegan'],
  allergens: ['milk'],
  calories: 120,
  mediaUrls: ['https://cdn.example/a.jpg'],
  upsellItemIds: ['7'],
  prepMinutes: 8,
};

describe('buildBranchOverrideUpsert', () => {
  it('86s an item without dropping its price, prep time or menu details', () => {
    expect(buildBranchOverrideUpsert(4, '42', stored, { isVisible: false })).toEqual({
      locationId: '4',
      menuItemId: '42',
      isVisible: false,
      hasPriceOverride: true,
      priceOverride: 5,
      displayOrder: 3,
      featuredBadge: 'New',
      dietaryTags: ['vegan'],
      allergens: ['milk'],
      calories: 120,
      mediaUrls: ['https://cdn.example/a.jpg'],
      upsellItemIds: ['7'],
      prepMinutes: 8,
    });
  });

  it('sets, keeps zero, and clears the prep time', () => {
    expect(buildBranchOverrideUpsert(4, '42', stored, { prepMinutes: 15 }).prepMinutes).toBe(15);
    expect(buildBranchOverrideUpsert(4, '42', stored, { prepMinutes: 0 }).prepMinutes).toBe(0);
    expect(buildBranchOverrideUpsert(4, '42', stored, { prepMinutes: null })).not.toHaveProperty(
      'prepMinutes'
    );
  });

  it('creates a visible row with no override for an item without one', () => {
    expect(buildBranchOverrideUpsert(0, '42', undefined, { prepMinutes: 6 })).toEqual({
      menuItemId: '42',
      isVisible: true,
      hasPriceOverride: false,
      priceOverride: 0,
      displayOrder: 0,
      featuredBadge: '',
      dietaryTags: [],
      allergens: [],
      calories: 0,
      mediaUrls: [],
      upsellItemIds: [],
      prepMinutes: 6,
    });
  });
});

describe('parsePrepMinutes', () => {
  it.each([
    ['', null],
    ['  ', null],
    ['0', 0],
    ['120', 120],
    ['121', 'invalid'],
    ['-1', 'invalid'],
    ['2.5', 'invalid'],
    ['abc', 'invalid'],
  ])('%j -> %j', (raw, expected) => {
    expect(parsePrepMinutes(raw)).toBe(expected);
  });
});
