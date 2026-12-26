import path from 'node:path';
import { fireEvent, render, screen } from '@testing-library/react';
import { beforeAll, beforeEach, expect, it, vi } from 'vitest';
import { initTestI18nFrom } from '../../../../../../test/i18nTestInstance';
import { DealFormModal } from './DealModals';

const mocks = vi.hoisted(() => ({ create: vi.fn(), reps: vi.fn() }));
vi.mock('../../../../../shared/stores/userStore', () => ({
  useUserStore: (select: (state: { user: { id: number } }) => unknown) =>
    select({ user: { id: 7 } }),
}));
vi.mock('../data/queries', async (importOriginal) => ({
  ...(await importOriginal<typeof import('../data/queries')>()),
  usePipelines: () => ({ data: [] }),
  useReps: mocks.reps,
  useCreateDeal: () => ({ mutate: mocks.create }),
  useUpdateDeal: () => ({ isPending: false }),
}));

const reps = [
  { id: '5', name: 'Noor' },
  { id: '7', name: 'Alex' },
];
beforeAll(() => initTestI18nFrom(path.resolve(__dirname, '../../../locales')));
beforeEach(() => {
  mocks.create.mockClear();
  mocks.reps.mockReturnValue({ data: reps });
});

it('defaults to the eligible creator when reps arrive without losing the draft', () => {
  mocks.reps.mockReturnValue({ data: undefined });
  const view = render(<DealFormModal open onClose={vi.fn()} />);
  fireEvent.change(screen.getByLabelText('Deal title'), { target: { value: 'Renewal' } });
  mocks.reps.mockReturnValue({ data: reps });
  view.rerender(<DealFormModal open onClose={vi.fn()} />);
  expect(screen.getByLabelText('Owner')).toHaveDisplayValue('Alex');
  fireEvent.click(screen.getByRole('button', { name: 'Save' }));
  expect(mocks.create.mock.calls[0][0]).toMatchObject({ title: 'Renewal', assignedTo: '7' });
});

it.each(['5', ''])('respects an explicit owner selection of "%s"', (value) => {
  render(<DealFormModal open onClose={vi.fn()} />);
  fireEvent.change(screen.getByLabelText('Deal title'), { target: { value: 'Renewal' } });
  fireEvent.change(screen.getByLabelText('Owner'), { target: { value } });
  fireEvent.click(screen.getByRole('button', { name: 'Save' }));
  expect(mocks.create.mock.calls[0][0].assignedTo).toBe(value || undefined);
});

it('does not assign an existing unassigned deal to the editor', () => {
  render(<DealFormModal open onClose={vi.fn()} deal={{ id: '3', title: 'Renewal' }} />);
  expect(screen.getByLabelText('Owner')).toHaveDisplayValue('Unassigned');
});

it('does not assign a creator outside the rep list', () => {
  mocks.reps.mockReturnValue({ data: reps.slice(0, 1) });
  render(<DealFormModal open onClose={vi.fn()} />);
  expect(screen.getByLabelText('Owner')).toHaveDisplayValue('Unassigned');
});
