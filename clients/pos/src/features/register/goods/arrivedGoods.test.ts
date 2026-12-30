import { describe, expect, it } from 'vitest';
import { typedDecimal } from '../../../shared/utils/amount';
import { MAX_LINES, entryGoods, goodsProblem, type ArrivedLine } from './arrivedGoods';

const line = (change: Partial<ArrivedLine> = {}): ArrivedLine => ({
  key: 'k',
  productId: '51',
  name: 'Milk',
  unit: 'l',
  quantity: '1',
  unitCost: '',
  orderLineId: null,
  ...change,
});

describe('arrivedGoods', () => {
  it('reads a typed decimal the way the server does, Arabic digits and commas included', () => {
    expect(typedDecimal(' 12.5 ', 'en')).toBe('12.5');
    expect(typedDecimal('2,25', 'en')).toBe('2.25');
    expect(typedDecimal('8,50', 'en')).toBe('8.50');
    expect(typedDecimal('\u0663\u066b\u0665', 'ar')).toBe('3.5');
    expect(typedDecimal('\u06f1\u06f2', 'en')).toBe('12');
    for (const text of ['1.2345', '1.', '-1', '1e3', '', 'two']) expect(typedDecimal(text, 'en')).toBeNull();
  });

  it.each(['en', 'ar'])('reads a comma before three digits as thousands (%s)', (locale) => {
    expect(typedDecimal('1,500', locale)).toBe('1500');
    expect(typedDecimal('1,000', locale)).toBe('1000');
    expect(typedDecimal('89,500,000', locale)).toBe('89500000');
    expect(typedDecimal('1,500.25', locale)).toBe('1500.25');
    expect(typedDecimal('\u0661\u066c\u0665\u0660\u0660', locale)).toBe('1500');
  });

  it('keeps the comma as the decimal mark in French', () => {
    expect(typedDecimal('8,50', 'fr')).toBe('8.50');
    expect(typedDecimal('1,125', 'fr')).toBe('1.125');
  });

  it.each(['en', 'ar', 'fr'])('never reads a point as thousands (%s)', (locale) => {
    expect(typedDecimal('1.125', locale)).toBe('1.125');
    expect(typedDecimal('0.500', locale)).toBe('0.500');
  });

  it.each(['1,50,000', '1,5,0', '1,500,00', '1.500.000', '0,500,000'])('refuses %s instead of guessing', (text) => {
    expect(typedDecimal(text, 'en')).toBeNull();
  });

  it('reads 0,125 as a fraction, since no thousands start with zero', () => {
    expect(typedDecimal('0,125', 'en')).toBe('0.125');
  });

  it.each(['1,500', '\u0661,\u0665\u0660\u0660', '100,000'])('refuses the unit cost %s in French, where it reads two ways', (unitCost) => {
    expect(goodsProblem({ order: null, lines: [line({ unitCost })] }, 'fr')).toBe('register.goods.errors.unitCostTwoWays');
    expect(goodsProblem({ order: null, lines: [line({ unitCost })] }, 'en')).toBeNull();
    expect(goodsProblem({ order: null, lines: [line({ unitCost })] }, 'ar')).toBeNull();
  });

  it.each(['1,000', '1,125', '\u0661,\u0660\u0660\u0660'])('refuses the quantity %s in French, where it reads two ways', (quantity) => {
    expect(goodsProblem({ order: null, lines: [line({ quantity })] }, 'fr')).toBe('register.goods.errors.quantityTwoWays');
    expect(goodsProblem({ order: null, lines: [line({ quantity })] }, 'en')).toBeNull();
    expect(goodsProblem({ order: null, lines: [line({ quantity })] }, 'ar')).toBeNull();
  });

  it.each(['1000', '1.125', '2,5', '0,125'])('takes the quantity %s in French, which reads one way', (quantity) => {
    expect(goodsProblem({ order: null, lines: [line({ quantity })] }, 'fr')).toBeNull();
  });

  it.each([['1500', '1500'], ['1.500', '1.500'], ['8,50', '8.50'], ['0,125', '0.125'], ['1234,500', '1234.500']])(
    'takes the unit cost %s in French, which reads one way',
    (unitCost, sent) => {
      const lines = [line({ quantity: '1.125', unitCost })];
      expect(goodsProblem({ order: null, lines }, 'fr')).toBeNull();
      expect(entryGoods({ order: null, lines }, 'fr')?.items[0]).toEqual({ product_id: '51', quantity: '1.125', unit_cost: sent });
    }
  );

  it('counts typed thousands against the limits and sends them whole', () => {
    const lines = [line({ quantity: '1,000', unitCost: '1,500' })];
    expect(goodsProblem({ order: null, lines }, 'en')).toBeNull();
    expect(entryGoods({ order: null, lines }, 'en')?.items).toEqual([
      { product_id: '51', quantity: '1000', unit_cost: '1500' },
    ]);
    expect(goodsProblem({ order: null, lines: [line({ quantity: '1,000,001' })] }, 'en')).toBe(
      'register.goods.errors.tooMuch'
    );
  });

  it('asks for how much arrived on every line', () => {
    expect(goodsProblem({ order: null, lines: [line()] }, 'en')).toBeNull();
    expect(goodsProblem({ order: null, lines: [line({ quantity: '0' })] }, 'en')).toBe('register.goods.errors.quantity');
    expect(goodsProblem({ order: null, lines: [line({ quantity: '' })] }, 'en')).toBe('register.goods.errors.quantity');
    expect(goodsProblem({ order: null, lines: [line({ quantity: 'two' })] }, 'en')).toBe('register.goods.errors.quantity');
  });

  it('refuses more of one product than the server takes, counting all its lines', () => {
    const lines = [line({ quantity: '600000' }), line({ key: 'b', quantity: '400000.001' })];
    expect(goodsProblem({ order: null, lines }, 'en')).toBe('register.goods.errors.tooMuch');
    expect(goodsProblem({ order: null, lines: [line({ quantity: '1000000' })] }, 'en')).toBeNull();
  });

  it('takes an empty unit cost but not one the server would refuse', () => {
    expect(goodsProblem({ order: null, lines: [line({ unitCost: '0' })] }, 'en')).toBeNull();
    expect(goodsProblem({ order: null, lines: [line({ unitCost: '1000000000' })] }, 'en')).toBeNull();
    expect(goodsProblem({ order: null, lines: [line({ unitCost: '1000000000.001' })] }, 'en')).toBe(
      'register.goods.errors.unitCost'
    );
    expect(goodsProblem({ order: null, lines: [line({ unitCost: 'abc' })] }, 'en')).toBe('register.goods.errors.unitCost');
  });

  it('refuses more lines than one entry takes', () => {
    const lines = Array.from({ length: MAX_LINES + 1 }, (_, i) => line({ key: `${i}`, productId: `${i}` }));
    expect(goodsProblem({ order: null, lines }, 'en')).toBe('register.goods.errors.tooManyLines');
  });

  it('sends nothing when nothing arrived', () => {
    expect(entryGoods({ order: { id: '77', number: 'PO-77' }, lines: [] }, 'en')).toBeNull();
  });

  it('sends each line in the server form, with its order line only under an order', () => {
    const lines = [
      line({ quantity: '2,5', unitCost: '\u0663', orderLineId: '701' }),
      line({ key: 'b', productId: '52', quantity: '1' }),
    ];
    expect(entryGoods({ order: { id: '77', number: 'PO-77' }, lines }, 'en')).toEqual({
      purchaseOrderId: '77',
      items: [
        { product_id: '51', quantity: '2.5', unit_cost: '3', purchase_order_item_id: '701' },
        { product_id: '52', quantity: '1' },
      ],
    });
    expect(entryGoods({ order: null, lines }, 'en')?.items[0]).toEqual({
      product_id: '51',
      quantity: '2.5',
      unit_cost: '3',
    });
  });
});
