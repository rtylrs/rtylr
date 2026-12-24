import fs from 'node:fs';
import path from 'node:path';
import { render } from '@testing-library/react';
import i18next from 'i18next';
import { I18nextProvider } from 'react-i18next';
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

describe('TaxBreakdown in Arabic and French', () => {
  // A separate instance, built as the app builds it (the whole locale tree under
  // each namespace), so the English setup above stays as it is.
  const renderIn = async (lang: string) => {
    const dir = path.resolve(__dirname, `../../locales/${lang}`);
    const tree = Object.fromEntries(
      fs
        .readdirSync(dir)
        .filter((file) => file.endsWith('.json'))
        .map((file) => [
          file.replace(/\.json$/, ''),
          JSON.parse(fs.readFileSync(path.join(dir, file), 'utf8')),
        ])
    );
    const i18n = i18next.createInstance();
    await i18n.init({
      lng: lang,
      resources: { [lang]: { financeCommon: tree } },
      interpolation: { escapeValue: false },
    });
    return render(
      <I18nextProvider i18n={i18n}>
        <TaxBreakdown
          items={[{ id: 'a', description: 'Design', quantity: 2, unitPrice: 150, taxRate: 10 }]}
        />
      </I18nextProvider>
    );
  };

  it.each([
    ['ar', 'الضريبة (10.0% من '],
    ['fr', 'Taxe (10.0 % de '],
  ])('renders the %s label around an isolated amount', async (lang, start) => {
    const { container } = await renderIn(lang);

    expect(container.textContent).toContain(`${start}$300.00)`);
    const amount = [...container.querySelectorAll<HTMLElement>('[style]')].find(
      (el) => el.textContent === '$300.00' && el.style.unicodeBidi === 'isolate'
    );
    expect(amount, lang).toBeDefined();
  });
});
