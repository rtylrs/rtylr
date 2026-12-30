import fs from 'node:fs';
import path from 'node:path';
import { fireEvent, render, screen, waitFor, within } from '@testing-library/react';
import { beforeEach, describe, expect, it, vi } from 'vitest';
import type { ImportLeadRowsBody } from '@voxire/voxie/crm/sales/v1/types';
import { initTestI18nFrom } from '../../../../../test/i18nTestInstance';

const mocks = vi.hoisted(() => ({ send: vi.fn() }));
vi.mock('@voxire/components', () => ({ HelmetContainer: () => null }));
vi.mock('@tanstack/react-router', () => ({ useNavigate: () => vi.fn() }));
vi.mock('@tanstack/react-query', () => ({
  useQueryClient: () => ({ invalidateQueries: vi.fn() }),
}));
vi.mock('../../shared/components/ui', () => ({
  Breadcrumbs: () => null,
  ConfirmModal: () => null,
  Button: (props: { children: React.ReactNode; onClick?: () => void; disabled?: boolean }) => (
    <button onClick={props.onClick} disabled={props.disabled}>
      {props.children}
    </button>
  ),
}));
vi.mock('./components/common', () => ({ RepPicker: () => null }));
vi.mock('./data/queries', () => ({
  importClient: {
    startLeadImport: async () => ({ import: { id: '9' } }),
    importLeadRows: mocks.send,
    finishLeadImport: async () => ({}),
  },
  salesErrorMessage: () => 'failed',
  useLeadImports: () => ({ data: [] }),
  useUndoImport: () => ({ mutate: vi.fn() }),
}));

import { parseCsv } from '../../shared/lib/csv';
import LeadImport from './LeadImport';

const locales = path.resolve(__dirname, '../../locales');

describe.each(['en', 'ar', 'fr'])('importing amounts in %s', (language) => {
  const words = JSON.parse(fs.readFileSync(path.join(locales, language, 'crmSales.json'), 'utf8'));

  beforeEach(async () => {
    vi.clearAllMocks();
    mocks.send.mockResolvedValue({ results: [] });
    await initTestI18nFrom(locales, language);
  });

  const choose = (content: string) =>
    fireEvent.change(screen.getByLabelText(words.import.choose), {
      target: { files: [new File([content], 'list.csv', { type: 'text/csv' })] },
    });
  const start = () => {
    const buttons = screen.getAllByRole('button');
    return buttons[buttons.length - 1];
  };
  const sent = (call: number): ImportLeadRowsBody => mocks.send.mock.calls[call]?.[0].body;

  it('keeps rows out while nobody can read their amount, and says so before and after', async () => {
    render(<LeadImport />);
    choose('Company;Deal value\nCedar;8,50\nOlive;1.500\nPine;2k\n');

    const report = await screen.findByRole('region', { name: words.import.unreadTitle });
    const lines = within(report)
      .getAllByRole('listitem')
      .map((line) => line.textContent);
    expect(lines).toEqual([expect.stringMatching(/3.*1\.500$/), expect.stringMatching(/4.*2k$/)]);
    expect(report).toHaveTextContent(words.import.unreadHint);
    expect(screen.getByRole('cell', { name: '8.50' })).toBeInTheDocument();
    expect(screen.queryByRole('cell', { name: 'Olive' })).toBeNull();

    fireEvent.click(start());
    await waitFor(() => expect(screen.getByText(words.import.finished)).toBeInTheDocument());
    expect(sent(0).rows).toEqual([
      expect.objectContaining({
        row: 2,
        lead: expect.objectContaining({ companyName: 'Cedar', value: '8.50' }),
      }),
    ]);
    const after = screen.getByRole('region', { name: words.import.unreadTitle });
    expect(after).toHaveTextContent(words.import.unreadRetry);
    expect(after).toHaveTextContent('2k');
  });

  it('does not start an import when every row is kept out', async () => {
    render(<LeadImport />);
    choose('Company;Deal value\nOlive;1.500\n');
    await screen.findByRole('region', { name: words.import.unreadTitle });
    expect(start()).toBeDisabled();
  });

  it('takes the kept rows back from the offered file, each with every detail', async () => {
    const files: Blob[] = [];
    URL.createObjectURL = (blob) => `blob:${files.push(blob as Blob)}`;
    URL.revokeObjectURL = () => undefined;
    vi.spyOn(HTMLAnchorElement.prototype, 'click').mockImplementation(() => undefined);

    render(<LeadImport />);
    choose(
      'Company;Name;Email;Phone;"Deal, value";Notes\n' +
        'Cedar;Sam Test;;;8,50\n' +
        ';Lee Test;;;1.500\n' +
        ';Ana Test;ana@example.invalid;;1.500;"a, b; c"\n' +
        ';Max Test;;70 123 456;1.500;"says ""hi"""\n' +
        '"Olive; Sons";Kim Test;;;1.500;"two\nlines"\n' +
        'Cedar;Sam Test;;;1.500\n'
    );
    fireEvent.change(await screen.findByLabelText(words.import.fields.value), {
      target: { value: '4' },
    });
    fireEvent.click(start());
    await waitFor(() => expect(screen.getByText(words.import.finished)).toBeInTheDocument());
    expect(sent(0).rows).toHaveLength(1);
    fireEvent.click(screen.getByRole('button', { name: /5/ }));

    const offered = await new Promise<string>((resolve) => {
      const reader = new FileReader();
      reader.onload = () => resolve(String(reader.result));
      reader.readAsText(files[0]);
    });
    // Split as the chosen file was, with the reason in its own column behind the details.
    const [header, ...rows] = parseCsv(offered, ';');
    expect(header).toEqual([
      ...['Company', 'Name', 'Email', 'Phone', 'Deal, value', 'Notes'],
      words.import.errorColumn,
    ]);
    expect(rows).toHaveLength(5);
    for (const row of rows) expect(row[6]).toContain('1.500');

    fireEvent.click(screen.getByRole('button', { name: words.import.another }));
    choose(offered.replace(/;1\.500;/g, ';8,50;'));
    fireEvent.change(await screen.findByLabelText(words.import.fields.value), {
      target: { value: '4' },
    });
    expect(screen.queryByRole('region', { name: words.import.unreadTitle })).toBeNull();
    fireEvent.click(start());
    await waitFor(() => expect(mocks.send).toHaveBeenCalledTimes(2));
    const lead = (fields: object) => expect.objectContaining({ value: '8.50', ...fields });
    expect(sent(1).rows?.map((row) => row.lead)).toEqual([
      lead({ firstName: 'Lee', companyName: '', email: '', phone: '', notes: '' }),
      lead({ firstName: 'Ana', email: 'ana@example.invalid', notes: 'a, b; c' }),
      lead({ firstName: 'Max', phone: '70 123 456', notes: 'says "hi"' }),
      lead({ firstName: 'Kim', companyName: 'Olive; Sons', notes: 'two\nlines' }),
      lead({ firstName: 'Sam', companyName: 'Cedar', notes: '' }),
    ]);
  });
});
