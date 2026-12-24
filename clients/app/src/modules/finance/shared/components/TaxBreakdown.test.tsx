import fs from 'node:fs';
import path from 'node:path';
import { render } from '@testing-library/react';
import { beforeAll, describe, expect, it } from 'vitest';

import TaxBreakdown from './TaxBreakdown';
import { initTestI18n } from '../testing/i18n';

beforeAll(async () => {
  await initTestI18n('en');
});

describe('TaxBreakdown', () => {
  it('labels each rate through the locale, with its taxable amount', () => {
    const { container } = render(
      <TaxBreakdown
        items={[
          { id: 'a', description: 'Design', quantity: 2, unitPrice: 150, taxRate: 10 },
          { id: 'b', description: 'Hosting', quantity: 1, unitPrice: 100, taxRate: 0 },
        ]}
      />
    );

    expect(container.textContent).toContain('Tax (10.0% of $300.00)');
    expect(container.textContent).toContain('Tax (0.0% of $100.00)');
  });

  it('has the label, with its amount slot, in every language', () => {
    for (const lang of ['en', 'ar', 'fr']) {
      const file = path.resolve(__dirname, `../../locales/${lang}/financeCommon.json`);
      const label = JSON.parse(fs.readFileSync(file, 'utf8')).taxOfAmount;
      expect(label, lang).toContain('{{rate}}');
      expect(label, lang).toContain('<amount/>');
    }
  });
});
