import { describe, expect, it } from 'vitest';
import {
  extractUnresolvedPricedItemIds,
  findFailingCartItems,
  formatFailingItemNames,
  UnresolvedPriceError,
} from './unresolvedPriceError';
import type { CartItem } from '../../shared/stores/cartStore';

const makeItem = (overrides: Partial<CartItem>): CartItem => ({
  id: 'line-1',
  lineId: 'line-1',
  productId: 10,
  name: 'Espresso',
  unitPrice: 4,
  price: 4,
  quantity: 1,
  modifiers: [],
  discountPct: 0,
  discountAmount: 0,
  taxRate: 0,
  status: 'pending',
  ...overrides,
});

describe('unresolvedPriceError', () => {
  it('extracts structured failing item IDs from OneKit ApiError json and raw body', () => {
    expect(
      extractUnresolvedPricedItemIds({
        statusCode: 400,
        json: {
          code: 'unresolved_item_price',
          message: 'Item price could not be resolved',
          failing_menu_item_ids: [101, '202'],
          failing_combo_ids: [303],
          failing_modifier_ids: [404],
        },
      }),
    ).toEqual({
      menuItemIds: [101, 202],
      comboIds: [303],
      modifierIds: [404],
    });

    expect(
      extractUnresolvedPricedItemIds({
        statusCode: 400,
        body: JSON.stringify({ failing_menu_item_ids: [55, 55] }),
      }),
    ).toEqual({
      menuItemIds: [55],
      comboIds: [],
      modifierIds: [],
    });
  });

  it('extracts failing IDs from Axios response.data and nested cause', () => {
    expect(
      extractUnresolvedPricedItemIds({
        cause: {
          response: {
            data: {
              failingMenuItemIds: [77],
              failingModifierIds: [88],
            },
          },
        },
      }),
    ).toEqual({
      menuItemIds: [77],
      comboIds: [],
      modifierIds: [88],
    });
  });

  it('never parses message text when structured IDs are absent', () => {
    expect(
      extractUnresolvedPricedItemIds(
        new Error('Item price could not be resolved for item 101 and 202'),
      ),
    ).toBeNull();
  });

  it('unwraps UnresolvedPriceError directly', () => {
    const err = new UnresolvedPriceError({
      menuItemIds: [9],
      comboIds: [],
      modifierIds: [],
    });
    expect(extractUnresolvedPricedItemIds(err)).toEqual({
      menuItemIds: [9],
      comboIds: [],
      modifierIds: [],
    });
  });

  it('matches only failing menu items, combos, and modifiers in the cart', () => {
    const valid = makeItem({ id: '1', lineId: '1', productId: 10, name: 'Latte' });
    const badMenu = makeItem({ id: '2', lineId: '2', productId: 999, name: 'Removed Croissant' });
    const badCombo = makeItem({
      id: '3',
      lineId: '3',
      productId: 10,
      comboId: 50,
      name: 'Foreign Combo',
    });
    const badMod = makeItem({
      id: '4',
      lineId: '4',
      productId: 10,
      name: 'Tea',
      modifiers: [{ id: 808, name: 'Foreign Syrup', priceDelta: 1 }],
    });

    const failing = findFailingCartItems([valid, badMenu, badCombo, badMod], {
      menuItemIds: [999],
      comboIds: [50],
      modifierIds: [808],
    });
    expect(failing.map((i) => i.lineId)).toEqual(['2', '3', '4']);
    expect(formatFailingItemNames(failing)).toBe('Removed Croissant, Foreign Combo, Tea');
  });
});
