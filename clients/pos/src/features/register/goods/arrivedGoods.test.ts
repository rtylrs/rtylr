import { describe, expect, it } from 'vitest';
import { MAX_LINES, entryGoods, goodsProblem, plainDecimal, type ArrivedLine } from './arrivedGoods';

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
    expect(plainDecimal(' 12.5 ')).toBe('12.5');
    expect(plainDecimal('2,25')).toBe('2.25');
    expect(plainDecimal('\u0663\u066b\u0665')).toBe('3.5');
    expect(plainDecimal('\u06f1\u06f2')).toBe('12');
    expect(plainDecimal('1.2345')).toBeNull();
    expect(plainDecimal('1.')).toBeNull();
    expect(plainDecimal('-1')).toBeNull();
    expect(plainDecimal('1e3')).toBeNull();
    expect(plainDecimal('')).toBeNull();
  });

  it('asks for how much arrived on every line', () => {
    expect(goodsProblem({ order: null, lines: [line()] })).toBeNull();
    expect(goodsProblem({ order: null, lines: [line({ quantity: '0' })] })).toBe('register.goods.errors.quantity');
    expect(goodsProblem({ order: null, lines: [line({ quantity: '' })] })).toBe('register.goods.errors.quantity');
    expect(goodsProblem({ order: null, lines: [line({ quantity: 'two' })] })).toBe('register.goods.errors.quantity');
  });

  it('refuses more of one product than the server takes, counting all its lines', () => {
    const lines = [line({ quantity: '600000' }), line({ key: 'b', quantity: '400000.001' })];
    expect(goodsProblem({ order: null, lines })).toBe('register.goods.errors.tooMuch');
    expect(goodsProblem({ order: null, lines: [line({ quantity: '1000000' })] })).toBeNull();
  });

  it('takes an empty unit cost but not one the server would refuse', () => {
    expect(goodsProblem({ order: null, lines: [line({ unitCost: '0' })] })).toBeNull();
    expect(goodsProblem({ order: null, lines: [line({ unitCost: '1000000000' })] })).toBeNull();
    expect(goodsProblem({ order: null, lines: [line({ unitCost: '1000000000.001' })] })).toBe(
      'register.goods.errors.unitCost'
    );
    expect(goodsProblem({ order: null, lines: [line({ unitCost: 'abc' })] })).toBe('register.goods.errors.unitCost');
  });

  it('refuses more lines than one entry takes', () => {
    const lines = Array.from({ length: MAX_LINES + 1 }, (_, i) => line({ key: `${i}`, productId: `${i}` }));
    expect(goodsProblem({ order: null, lines })).toBe('register.goods.errors.tooManyLines');
  });

  it('sends nothing when nothing arrived', () => {
    expect(entryGoods({ order: { id: '77', number: 'PO-77' }, lines: [] })).toBeNull();
  });

  it('sends each line in the server form, with its order line only under an order', () => {
    const lines = [
      line({ quantity: '2,5', unitCost: '\u0663', orderLineId: '701' }),
      line({ key: 'b', productId: '52', quantity: '1' }),
    ];
    expect(entryGoods({ order: { id: '77', number: 'PO-77' }, lines })).toEqual({
      purchaseOrderId: '77',
      items: [
        { product_id: '51', quantity: '2.5', unit_cost: '3', purchase_order_item_id: '701' },
        { product_id: '52', quantity: '1' },
      ],
    });
    expect(entryGoods({ order: null, lines })?.items[0]).toEqual({
      product_id: '51',
      quantity: '2.5',
      unit_cost: '3',
    });
  });
});
