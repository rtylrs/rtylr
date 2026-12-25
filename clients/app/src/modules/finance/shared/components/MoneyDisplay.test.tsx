import { render, screen } from '@testing-library/react';
import { afterEach, describe, expect, it } from 'vitest';
import MoneyDisplay from './MoneyDisplay';
import { FINANCE_SETTINGS_DEFAULTS, useSettings } from '../lib/settings';

afterEach(() => {
  useSettings.setState({ currency: FINANCE_SETTINGS_DEFAULTS.currency });
});

describe('MoneyDisplay', () => {
  it('shows an amount with the decimals of its own currency', () => {
    render(<MoneyDisplay amount={1.235} currency="KWD" />);
    expect(screen.getByText(/^KWD\s1\.235$/)).toBeInTheDocument();
  });

  it('uses the decimals of the base currency when the amount has none', () => {
    useSettings.setState({ currency: 'BHD' });
    render(<MoneyDisplay amount={2} />);
    expect(screen.getByText(/^BHD\s2\.000$/)).toBeInTheDocument();
  });
});
