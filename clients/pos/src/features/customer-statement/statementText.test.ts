import { afterEach, describe, expect, it } from 'vitest';
import i18n, { switchLanguage } from '../../test/i18n';
import { toCustomerStatement, type CurrencyStatement, type StatementLine } from './statementApi';
import { MESSAGE_LINES, balanceText, lineTitle, statementMessage, whatsAppLink } from './statementText';

const t = (key: string, options?: Record<string, string>): string => i18n.t(key, options);

function line(overrides: Partial<StatementLine>): StatementLine {
  return {
    date: '2026-12-05',
    kind: 'order',
    number: 'A-2',
    method: null,
    amount: 6,
    balance: 14.88,
    ...overrides,
  };
}

function usd(overrides: Partial<CurrencyStatement> = {}): CurrencyStatement {
  return {
    currency: 'USD',
    opening: 8.88,
    closing: -15.12,
    owed: 0,
    storeCredit: 15.12,
    lines: [
      line({}),
      line({ date: '2026-12-14', kind: 'payment', number: null, method: 'card', amount: -30, balance: -15.12 }),
    ],
    ...overrides,
  };
}

function message(statements: CurrencyStatement[]): string {
  return statementMessage(
    {
      statement: { name: 'Rania Haddad', phone: null, statements },
      businessName: 'Corner Cafe',
      from: '2026-12-02',
      to: '2026-12-15',
      language: i18n.language,
    },
    t
  );
}

describe('statement message', () => {
  afterEach(() => switchLanguage('en'));

  it('lists what happened between the two balances, per currency', () => {
    const lira = usd({ currency: 'LBP', opening: 0, closing: 500000, lines: [line({ number: 'A-3', amount: 500000, balance: 500000 })] });
    expect(message([lira, usd()]).split('\n')).toEqual([
      'Corner Cafe',
      'Account statement for Rania Haddad',
      'From 12/2/2026 to 12/15/2026',
      '',
      'LBP',
      'Balance before: Nothing owed',
      '12/5/2026 · Order A-3: +LBP 500,000',
      'Balance: You owe LBP 500,000',
      '',
      'USD',
      'Balance before: You owe $8.88',
      '12/5/2026 · Order A-2: +$6.00',
      '12/14/2026 · Payment, card: −$30.00',
      'Balance: You have $15.12 in credit',
    ]);
  });

  it('opens a long message on the balance before its first line, so it still adds up', () => {
    const lines = Array.from({ length: MESSAGE_LINES + 3 }, (_, index) =>
      line({ number: `N-${index + 1}`, amount: 1, balance: 8.88 + index + 1 })
    );
    const text = message([usd({ lines, closing: 8.88 + lines.length })]);
    expect(text).not.toContain('N-3:');
    expect(text).toContain('N-4:');
    expect(text).toContain('Balance before: You owe $11.88');
    expect(text.match(/N-\d+/g)).toHaveLength(MESSAGE_LINES);
  });

  it('is written in the language of the till', async () => {
    await switchLanguage('ar');
    expect(message([usd()]).replace(/[⁨⁩]/g, '')).toContain('الرصيد: لكم رصيد $15.12');
    await switchLanguage('fr');
    expect(message([usd()])).toContain('Solde : Vous avez $15.12 d’avoir');
  });

  it('keeps decimals the currency is not usually shown with, so the lines add up', () => {
    const half = line({ number: 'A-3', amount: 1500.5, balance: 1500.5 });
    const lira = usd({
      currency: 'LBP',
      opening: 0,
      closing: 3001,
      lines: [half, line({ number: 'A-4', amount: 1500.5, balance: 3001 })],
    });
    expect(message([lira]).split('\n').slice(-3)).toEqual([
      '12/5/2026 · Order A-3: +LBP\u00A01,500.5',
      '12/5/2026 · Order A-4: +LBP\u00A01,500.5',
      'Balance: You owe LBP\u00A03,001',
    ]);
    expect(balanceText(-12.5, 'USD', t, 'till')).toBe('$12.50 in credit');
  });

  it('reads right to left in Arabic, even after a business name in Latin letters', async () => {
    expect(message([usd()])).not.toContain('\u200F');
    await switchLanguage('ar');
    const lines = message([usd()]).split('\n');
    expect(lines.filter((one) => one !== '' && !one.startsWith('\u200F'))).toEqual([]);
    expect(lines.filter((one) => one === '')).toHaveLength(1);
    // A payment and its method sit in an isolate of their own, which takes its
    // direction from what it opens on.
    expect(lines.find((one) => one.includes('بالبطاقة'))).toContain('\u2068\u200F\u2068دفعة');
  });
});

describe('balanceText and lineTitle', () => {
  it('says who owes whom', () => {
    expect(balanceText(5, 'USD', t, 'till')).toBe('Owes $5.00');
    expect(balanceText(-5, 'USD', t, 'till')).toBe('$5.00 in credit');
    expect(balanceText(0, 'USD', t, 'customer')).toBe('Nothing owed');
  });

  it('names a deposit by how it was paid and an unnumbered order by its kind', () => {
    expect(lineTitle(line({ kind: 'deposit', number: null, method: 'whish' }), t)).toBe('Deposit, Whish');
    expect(lineTitle(line({ number: null }), t)).toBe('Order on account');
  });
});

describe('whatsAppLink', () => {
  it.each([
    ['+961 70 123 456', '96170123456'],
    ['00961-70-123456', '96170123456'],
    ['70 123 456', ''],
    ['03123456', ''],
    [null, ''],
  ])('addresses %s as "%s"', (phone, number) => {
    expect(whatsAppLink(phone, 'You owe $5 & more')).toBe(
      `https://wa.me/${number}?text=You%20owe%20%245%20%26%20more`
    );
  });
});

describe('toCustomerStatement', () => {
  it('reads the server amounts and refuses one it cannot read', () => {
    const read = toCustomerStatement({
      customerName: 'Rania',
      statements: [
        {
          currency: 'KWD',
          openingBalance: '0.000',
          closingBalance: '-1.250',
          owed: '0.000',
          storeCredit: '1.250',
          lines: [{ date: '2026-12-05', kind: 'deposit', number: '', method: 'cash', amount: '-1.250', balance: '-1.250' }],
        },
      ],
    });
    expect(read).toEqual({
      name: 'Rania',
      phone: null,
      statements: [
        {
          currency: 'KWD',
          opening: 0,
          closing: -1.25,
          owed: 0,
          storeCredit: 1.25,
          lines: [{ date: '2026-12-05', kind: 'deposit', number: null, method: 'cash', amount: -1.25, balance: -1.25 }],
        },
      ],
    });
    expect(() => toCustomerStatement({ statements: [{ currency: 'USD', openingBalance: '0' }] })).toThrow(/Unreadable/);
  });
});
