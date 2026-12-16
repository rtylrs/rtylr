import { describe, expect, it } from 'vitest';
import { formatExactCurrencyAmount, formatUnknownRegisterType } from './exactMoney';

describe('formatExactCurrencyAmount', () => {
  it('preserves 3 decimal places for KWD, BHD, OMR and JOD', () => {
    expect(formatExactCurrencyAmount('1.250', 'KWD', 3, 'en')).toBe('KWD 1.250');
    expect(formatExactCurrencyAmount('0.375', 'BHD', 3, 'en')).toBe('BHD 0.375');
    expect(formatExactCurrencyAmount('1000.005', 'JOD', 3, 'en')).toBe('JOD 1,000.005');
    expect(formatExactCurrencyAmount('1000.005', 'OMR', 3, 'fr')).toBe('1\u202f000,005\u00a0OMR');
  });

  it('keeps huge decimal values exact without floating-point rounding', () => {
    expect(formatExactCurrencyAmount('9007199254740993.25', 'LBP', 2, 'en')).toBe(
      'LBP 9,007,199,254,740,993.25'
    );
  });

  it('handles zero-decimal currencies and negative values', () => {
    expect(formatExactCurrencyAmount('15000', 'JPY', 0, 'en')).toBe('JPY 15,000');
    expect(formatExactCurrencyAmount('-12.50', 'USD', 2, 'en')).toBe('USD -12.50');
  });
});

describe('formatUnknownRegisterType', () => {
  it('turns unknown snake_case or kebab-case movement types into readable labels', () => {
    expect(formatUnknownRegisterType('supplier_payout')).toBe('Supplier payout');
    expect(formatUnknownRegisterType('petty-cash_run')).toBe('Petty cash run');
    expect(formatUnknownRegisterType('   ')).toBe('');
  });
});
