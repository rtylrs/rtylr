import path from 'node:path';
import { fireEvent, render, screen } from '@testing-library/react';
import { beforeAll, beforeEach, describe, expect, it, vi } from 'vitest';
import { initTestI18nFrom } from '../../../../../../test/i18nTestInstance';

const win = vi.hoisted(() => vi.fn());
vi.mock('../data/queries', async (importOriginal) => ({
  ...(await importOriginal<typeof import('../data/queries')>()),
  usePipelines: () => ({ data: [] }),
  useWinDeal: () => ({ mutate: win, isPending: false }),
}));
vi.mock('./common', () => ({ RepPicker: () => null }));

import { todayISO } from '../data/model';
import { WinDealModal } from './DealModals';

beforeAll(() => initTestI18nFrom(path.resolve(__dirname, '../../../locales')));
beforeEach(() => win.mockClear());

const deal = { id: '7', title: 'Care plan', value: '120.00', billing: 'monthly' };
const contract = () => win.mock.calls[0][0].contract;

describe('winning a deal', () => {
  it('signs the contract today, so it counts as recurring revenue', () => {
    render(<WinDealModal deal={deal} open onClose={vi.fn()} />);
    expect(screen.getByLabelText('Signed on')).toHaveValue(todayISO());
    fireEvent.click(screen.getByRole('button', { name: 'Mark won' }));
    expect(contract()).toMatchObject({ billing: 'monthly', signedAt: todayISO() });
  });

  it('drafts an unsigned contract once the date is cleared', () => {
    render(<WinDealModal deal={deal} open onClose={vi.fn()} />);
    fireEvent.change(screen.getByLabelText('Signed on'), { target: { value: '' } });
    fireEvent.click(screen.getByRole('button', { name: 'Mark won' }));
    expect(contract().signedAt).toBeUndefined();
  });
});
