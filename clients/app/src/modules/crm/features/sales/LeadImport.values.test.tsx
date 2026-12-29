import fs from 'node:fs';
import path from 'node:path';
import { fireEvent, render, screen, waitFor, within } from '@testing-library/react';
import { beforeEach, describe, expect, it, vi } from 'vitest';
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
  Button: ({ children, onClick }: { children: React.ReactNode; onClick?: () => void }) => (
    <button onClick={onClick}>{children}</button>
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

import LeadImport from './LeadImport';

const locales = path.resolve(__dirname, '../../locales');

describe.each(['en', 'ar', 'fr'])('importing amounts in %s', (language) => {
  const words = JSON.parse(fs.readFileSync(path.join(locales, language, 'crmSales.json'), 'utf8'));

  beforeEach(async () => {
    vi.clearAllMocks();
    mocks.send.mockResolvedValue({ results: [] });
    await initTestI18nFrom(locales, language);
  });

  it('names the amounts nobody can read before and after the import', async () => {
    render(<LeadImport />);
    const csv = 'Company;Deal value\nCedar;8,50\nOlive;1.500\nPine;2k\n';
    fireEvent.change(screen.getByLabelText(words.import.choose), {
      target: { files: [new File([csv], 'list.csv', { type: 'text/csv' })] },
    });

    const report = await screen.findByRole('region', { name: words.import.unreadTitle });
    const lines = within(report)
      .getAllByRole('listitem')
      .map((line) => line.textContent);
    expect(lines).toEqual([expect.stringMatching(/3.*1\.500$/), expect.stringMatching(/4.*2k$/)]);
    expect(screen.getByRole('cell', { name: '8.50' })).toBeInTheDocument();

    const start = screen
      .getAllByRole('button')
      .find((button) => button.textContent?.includes('3') && !report.contains(button));
    if (!start) throw new Error('no import button');
    fireEvent.click(start);

    await waitFor(() => expect(screen.getByText(words.import.finished)).toBeInTheDocument());
    const [{ body }] = mocks.send.mock.calls[0] ?? [{}];
    expect(body.rows.map((row: { lead: { value?: string } }) => row.lead.value)).toEqual([
      '8.50',
      undefined,
      undefined,
    ]);
    const after = screen.getByRole('region', { name: words.import.unreadTitle });
    expect(after).toHaveTextContent('2k');
    expect(after).toHaveTextContent(words.import.fillDuplicates);
  });
});
