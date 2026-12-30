import { describe, expect, it, vi } from 'vitest';
import { csvCell, detectDelimiter, parseCsv } from '../../../shared/lib/csv';
import {
  CHUNK_SIZE,
  guessMapping,
  type ImportTransport,
  mappingNamesLead,
  rowToLead,
  runLeadImport,
  unreadValues,
  valueDecimal,
} from './leadImport';

describe('guessMapping', () => {
  it('maps common English headers', () => {
    const mapping = guessMapping([
      'First Name',
      'Last Name',
      'Company',
      'E-mail',
      'Phone Number',
      'Job Title',
      'Deal value',
    ]);
    expect(mapping).toEqual({
      firstName: 0,
      lastName: 1,
      companyName: 2,
      email: 3,
      phone: 4,
      jobTitle: 5,
      value: 6,
    });
  });

  it('maps French and Arabic headers, accents and hamza included', () => {
    expect(
      guessMapping(['Prénom', 'Nom de famille', 'Société', 'Téléphone', 'Courriel'])
    ).toMatchObject({
      firstName: 0,
      lastName: 1,
      companyName: 2,
      phone: 3,
      email: 4,
    });
    expect(
      guessMapping(['الاسم الأول', 'اسم العائلة', 'الشركة', 'رقم الهاتف', 'البريد الإلكتروني'])
    ).toMatchObject({
      firstName: 0,
      lastName: 1,
      companyName: 2,
      phone: 3,
      email: 4,
    });
  });

  it('uses a single name column only when there is no first name', () => {
    expect(guessMapping(['Name', 'Phone'])).toEqual({ fullName: 0, phone: 1 });
    expect(mappingNamesLead({ phone: 1 })).toBe(false);
    expect(mappingNamesLead({ fullName: 0 })).toBe(true);
  });
});

describe('rowToLead', () => {
  it('splits a full name and reads amounts with thousands separators', () => {
    const lead = rowToLead(
      ['Jane van Doe', '$1,500.5', 'Acme'],
      { fullName: 0, value: 1, companyName: 2 },
      'monthly',
      '.'
    );
    expect(lead).toMatchObject({
      firstName: 'Jane',
      lastName: 'van Doe',
      value: '1500.50',
      billing: 'monthly',
      companyName: 'Acme',
    });
  });

  it('drops an unreadable value instead of failing the row', () => {
    expect(
      rowToLead(['Acme', 'call me'], { companyName: 0, value: 1 }, 'one_time', '.').value
    ).toBeUndefined();
  });
});

describe('amounts in the value column', () => {
  const read = (cell: string, decimal = '.') =>
    rowToLead(['Acme', cell], { companyName: 0, value: 1 }, 'one_time', decimal).value;

  it.each([
    ['8,50', '8.50'],
    ['8.50', '8.50'],
    ['1500', '1500.00'],
    ['1.500,50', '1500.50'],
    ['1,500.50', '1500.50'],
    ['1 500,50 €', '1500.50'],
    ['$1,500.5', '1500.50'],
    ['US$ 1500', '1500.00'],
    ['1500 LBP', '1500.00'],
    ['L.L. 1500', '1500.00'],
    ['1500 DH', '1500.00'],
    ['٨٫٥٠ د.إ', '8.50'],
    ['1500 ليرة', '1500.00'],
  ])('reads %s', (cell, value) => {
    expect(read(cell)).toBe(value);
    expect(read(cell, ',')).toBe(value);
  });

  it.each(['1.500', '0,125', '2k', '1.5k', '5 MIO', '5 مليون', '-50', '(50)', 'call me 2', '1-2'])(
    'leaves %s out and says so',
    (cell) => {
      expect(read(cell)).toBeUndefined();
      expect(unreadValues([['Acme', cell]], { companyName: 0, value: 1 }, '.')).toEqual([
        { line: 2, typed: cell },
      ]);
    }
  );

  it('keeps out an amount that is too high to store', () => {
    expect(read('9,999,999,999.99')).toBe('9999999999.99');
    expect(read('10,000,000,000')).toBeUndefined();
  });

  it('keeps out a marked amount and tells it without the mark', () => {
    expect(read('1,500 ?')).toBeUndefined();
    expect(unreadValues([['Acme', '1,500 ?']], { companyName: 0, value: 1 }, '.')).toEqual([
      { line: 2, typed: '1,500' },
    ]);
  });

  it('takes a decimal comma beside Arabic digits as a sign of the column too', () => {
    const mapping = { companyName: 0, value: 1 };
    for (const written of ['٨,٥٠', '٨،٥٠', '٨،٥٠ دولار']) {
      const rows = [
        ['Cedar', written],
        ['Acme', '١,٥٠٠'],
      ];
      expect(valueDecimal(rows, mapping, 'ar')).toBe(',');
      expect(unreadValues(rows, mapping, valueDecimal(rows, mapping, 'ar'))).toEqual([
        { line: 3, typed: '١,٥٠٠' },
      ]);
    }
    expect(valueDecimal([['Acme', '١,٥٠٠']], mapping, 'ar')).toBe('.');
  });

  it('does not report an empty cell or a column that is not imported', () => {
    expect(unreadValues([['Acme', ' ']], { companyName: 0, value: 1 }, '.')).toEqual([]);
    expect(unreadValues([['Acme', '2k']], { companyName: 0 }, '.')).toEqual([]);
  });

  it('reads 1,500 as thousands only where no comma is a decimal mark', () => {
    const mapping = { companyName: 0, value: 1 };
    const english = [['Acme', '1,500']];
    const french = [
      ['Acme', '1,500'],
      ['Cedar', '8,50 €'],
    ];
    expect(valueDecimal(english, mapping, 'en')).toBe('.');
    expect(valueDecimal(english, mapping, 'ar')).toBe('.');
    expect(valueDecimal(english, mapping, 'fr')).toBe(',');
    expect(valueDecimal(french, mapping, 'en')).toBe(',');
    expect(read('1,500', '.')).toBe('1500.00');
    expect(read('1,500', ',')).toBeUndefined();
  });
});

describe('parseCsv', () => {
  it.each(['+961 70 123 456', '=1+1', ' =1+1', '\t=1+1', '-5', '@sam'])(
    'keeps a spreadsheet from running %s',
    (text) => {
      expect(csvCell(text).replace(/"/g, '')).toBe(`'${text}`);
      expect(parseCsv(`Phone\n${csvCell(text)}`)).toEqual([['Phone'], [text]]);
    }
  );

  it('leaves an apostrophe that is part of a name', () => {
    expect(parseCsv("Name\n'Sam'")).toEqual([['Name'], ["'Sam'"]]);
  });

  it('detects semicolon and tab delimiters and strips a BOM', () => {
    expect(detectDelimiter('a;b;"c;d"\n1;2;3')).toBe(';');
    expect(parseCsv('﻿name;phone\n"Doe; Jane";123')).toEqual([
      ['name', 'phone'],
      ['Doe; Jane', '123'],
    ]);
    expect(parseCsv('name\tphone\nAcme\t555')).toEqual([
      ['name', 'phone'],
      ['Acme', '555'],
    ]);
  });
});

function transport(
  overrides: Partial<ImportTransport> = {}
): ImportTransport & { sent: number[][] } {
  const sent: number[][] = [];
  return {
    sent,
    start: vi.fn(async () => ({ id: '9' })),
    send: vi.fn<ImportTransport['send']>(async (_id, body) => {
      sent.push((body.rows ?? []).map((row) => row.row ?? 0));
      return {
        results: (body.rows ?? []).map((row) =>
          row.lead?.companyName === 'Bad'
            ? { row: row.row, outcome: 'failed', error: 'no name' }
            : { row: row.row, outcome: 'created' }
        ),
      };
    }),
    finish: vi.fn(async () => ({})),
    ...overrides,
  };
}

describe('runLeadImport', () => {
  const options = {
    fileName: 'list.csv',
    duplicates: 'skip' as const,
    source: 'list',
    billing: 'one_time',
    decimal: '.',
    unconfirmed: 'not confirmed',
    maybeSaved: 'maybe saved',
  };

  it('sends file rows in chunks with their line numbers and collects failures', async () => {
    const rows = Array.from({ length: CHUNK_SIZE + 3 }, (_, index) => [
      index === 1 ? 'Bad' : `Co ${index}`,
    ]);
    const fake = transport();
    const progress = vi.fn();
    const result = await runLeadImport(rows, { companyName: 0 }, options, fake, progress);

    expect(fake.sent).toHaveLength(2);
    expect(fake.sent[0][0]).toBe(2);
    expect(fake.sent[1]).toEqual([CHUNK_SIZE + 2, CHUNK_SIZE + 3, CHUNK_SIZE + 4]);
    expect(result.progress).toMatchObject({
      sent: CHUNK_SIZE + 3,
      created: CHUNK_SIZE + 2,
      failed: 1,
    });
    expect(result.failures).toEqual([{ line: 3, error: 'no name' }]);
    expect(fake.finish).toHaveBeenCalledWith('9');
    expect(progress).toHaveBeenLastCalledWith(expect.objectContaining({ sent: CHUNK_SIZE + 3 }));
  });

  it('leaves kept rows out, counts them as failed and keeps the line numbers', async () => {
    const fake = transport();
    const start = vi.spyOn(fake, 'start');
    const kept = [{ line: 3, error: 'unclear amount' }];
    const result = await runLeadImport(
      [['Cedar'], ['Olive'], ['Pine']],
      { companyName: 0 },
      { ...options, kept },
      fake,
      () => undefined
    );
    expect(start).toHaveBeenCalledWith('list.csv', 2);
    expect(fake.sent).toEqual([[2, 4]]);
    expect(result.progress).toMatchObject({ total: 3, sent: 3, created: 2, failed: 1 });
    expect(result.failures).toEqual(kept);
  });

  it('retries a transient failure but not a rejected request', async () => {
    vi.useFakeTimers();
    try {
      let calls = 0;
      const flaky = transport({
        send: vi.fn<ImportTransport['send']>(async (_id, body) => {
          calls += 1;
          if (calls === 1) throw Object.assign(new Error('bad gateway'), { statusCode: 502 });
          return {
            results: (body.rows ?? []).map((row) => ({ row: row.row, outcome: 'created' })),
          };
        }),
      });
      const run = runLeadImport([['Acme']], { companyName: 0 }, options, flaky, () => undefined);
      await vi.runAllTimersAsync();
      await expect(run).resolves.toMatchObject({ progress: { created: 1 } });
      expect(calls).toBe(2);

      const rejected = transport({
        send: vi.fn(async () => {
          throw Object.assign(new Error('closed'), { statusCode: 409 });
        }),
      });
      const stopped = await runLeadImport(
        [['Acme']],
        { companyName: 0 },
        options,
        rejected,
        () => undefined
      );
      expect(stopped.error).toEqual(expect.objectContaining({ message: 'closed' }));
      expect(rejected.send).toHaveBeenCalledTimes(1);
    } finally {
      vi.useRealTimers();
    }
  });

  it('returns every row that is not confirmed when a request fails halfway', async () => {
    vi.useFakeTimers();
    const rows = Array.from({ length: 2 * CHUNK_SIZE + 2 }, (_, index) => [
      index === 1 ? 'Bad' : 'Co',
    ]);
    const fake = transport();
    const { send } = fake;
    fake.send = vi.fn<ImportTransport['send']>(async (id, body) => {
      if (fake.sent.length > 0) throw new Error('connection lost');
      return send(id, body);
    });
    const kept = [{ line: 5, error: 'unclear amount' }];
    const running = runLeadImport(
      rows,
      { companyName: 0 },
      { ...options, kept },
      fake,
      () => undefined
    );
    await vi.runAllTimersAsync();
    const result = await running;
    vi.useRealTimers();
    expect(fake.send).toHaveBeenCalledTimes(4);
    expect(result).toMatchObject({ stopped: true, maybeSaved: CHUNK_SIZE });
    expect(result.error).toBeInstanceOf(Error);
    // The second group was sent and never answered, so the server may have saved it.
    const second = Array.from({ length: CHUNK_SIZE }, (_, index) => CHUNK_SIZE + 3 + index);
    expect(result.failures).toEqual([
      { line: 3, error: 'no name' },
      ...kept,
      ...second.map((line) => ({ line, error: 'maybe saved' })),
      { line: 2 * CHUNK_SIZE + 3, error: 'not confirmed' },
    ]);
    expect(result.progress).toMatchObject({ sent: CHUNK_SIZE + 1, failed: CHUNK_SIZE + 3 });
  });

  it('is not stopped when every row is confirmed and only the last call fails', async () => {
    const fake = transport({
      finish: vi.fn(async () => {
        throw Object.assign(new Error('closed'), { statusCode: 409 });
      }),
    });
    const result = await runLeadImport(
      [['Acme']],
      { companyName: 0 },
      options,
      fake,
      () => undefined
    );
    expect(result).toMatchObject({ stopped: false, failures: [], error: { message: 'closed' } });
  });

  it('stops between chunks when cancelled and still finishes the import', async () => {
    const controller = new AbortController();
    const fake = transport();
    const rows = Array.from({ length: CHUNK_SIZE * 3 }, () => ['Acme']);
    const result = await runLeadImport(
      rows,
      { companyName: 0 },
      options,
      fake,
      (progress) => {
        if (progress.sent >= CHUNK_SIZE) controller.abort();
      },
      controller.signal
    );
    expect(fake.sent).toHaveLength(1);
    expect(result.progress.sent).toBe(CHUNK_SIZE);
    expect(result.stopped).toBe(true);
    expect(result.failures).toHaveLength(CHUNK_SIZE * 2);
    expect(result.maybeSaved).toBe(0);
    expect(result.failures.every(({ error }) => error === 'not confirmed')).toBe(true);
    expect(fake.finish).toHaveBeenCalled();
  });
});
