import path from 'node:path';
import { fireEvent, render, screen } from '@testing-library/react';
import { beforeAll, beforeEach, expect, it, vi } from 'vitest';
import { initTestI18nFrom } from '../../../../../../test/i18nTestInstance';
import { createEffectiveAccess } from '../../../../../../test/effectiveAccess';
import { useUserStore } from '../../../../../shared/stores/userStore';
import { DealFormModal } from './DealModals';

const mocks = vi.hoisted(() => ({ create: vi.fn(), reps: vi.fn() }));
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
  useUserStore.setState({
    user: {
      id: 7,
      effectiveAccess: createEffectiveAccess('crm', {
        permissions: ['crm:customers:view', 'crm:customers:create', 'crm:customers:edit'],
      }),
    },
  });
  mocks.create.mockClear();
  mocks.reps.mockReturnValue({ data: reps });
});

it('blocks early submission until the creator resolves without losing the draft', () => {
  mocks.reps.mockReturnValue({ data: undefined, isLoading: true });
  const view = render(<DealFormModal open onClose={vi.fn()} />);
  fireEvent.change(screen.getByLabelText('Deal title'), { target: { value: 'Renewal' } });
  expect(screen.getByLabelText('Owner')).toHaveDisplayValue('Loading…');
  const save = screen.getByRole('button', { name: 'Save' });
  expect(save).toBeDisabled();
  fireEvent.click(save);
  fireEvent.submit(screen.getByLabelText('Deal title').closest('form')!);
  expect(mocks.create).not.toHaveBeenCalled();
  mocks.reps.mockReturnValue({ data: reps });
  view.rerender(<DealFormModal open onClose={vi.fn()} />);
  expect(screen.getByLabelText('Owner')).toHaveDisplayValue('Alex');
  fireEvent.click(screen.getByRole('button', { name: 'Save' }));
  expect(mocks.create).toHaveBeenCalledTimes(1);
  expect(mocks.create.mock.calls[0][0]).toMatchObject({ title: 'Renewal', assignedTo: '7' });
});

it('keeps an explicit Unassigned choice made before reps arrive', () => {
  mocks.reps.mockReturnValue({ data: undefined, isLoading: true });
  const view = render(<DealFormModal open onClose={vi.fn()} />);
  fireEvent.change(screen.getByLabelText('Deal title'), { target: { value: 'Renewal' } });
  fireEvent.change(screen.getByLabelText('Owner'), { target: { value: '' } });
  expect(screen.getByRole('button', { name: 'Save' })).toBeEnabled();
  mocks.reps.mockReturnValue({ data: reps, isLoading: false });
  view.rerender(<DealFormModal open onClose={vi.fn()} />);
  expect(screen.getByLabelText('Owner')).toHaveDisplayValue('Unassigned');
  fireEvent.click(screen.getByRole('button', { name: 'Save' }));
  expect(mocks.create.mock.calls[0][0].assignedTo).toBeUndefined();
});

it.each([
  { data: undefined, isError: true },
  { data: [], isError: false },
])('allows saving after a failed or empty lookup: $isError', (result) => {
  mocks.reps.mockReturnValue({ isLoading: true });
  const view = render(<DealFormModal open onClose={vi.fn()} />);
  fireEvent.change(screen.getByLabelText('Deal title'), { target: { value: 'Renewal' } });
  mocks.reps.mockReturnValue({ ...result, isLoading: false });
  view.rerender(<DealFormModal open onClose={vi.fn()} />);
  expect(screen.getByLabelText('Owner')).toHaveDisplayValue('Unassigned');
  fireEvent.click(screen.getByRole('button', { name: 'Save' }));
  expect(mocks.create.mock.calls[0][0].assignedTo).toBeUndefined();
});

it.each(['5', ''])('respects an explicit owner selection of "%s"', (value) => {
  render(<DealFormModal open onClose={vi.fn()} />);
  fireEvent.change(screen.getByLabelText('Deal title'), { target: { value: 'Renewal' } });
  fireEvent.change(screen.getByLabelText('Owner'), { target: { value } });
  fireEvent.click(screen.getByRole('button', { name: 'Save' }));
  expect(mocks.create.mock.calls[0][0].assignedTo).toBe(value || undefined);
});

it('does not assign an existing unassigned deal to the editor', () => {
  mocks.reps.mockReturnValue({ isLoading: true });
  render(<DealFormModal open onClose={vi.fn()} deal={{ id: '3', title: 'Renewal' }} />);
  expect(screen.getByLabelText('Owner')).toHaveDisplayValue('Unassigned');
  expect(screen.getByRole('button', { name: 'Save' })).toBeEnabled();
});

it('does not assign a creator outside the rep list', () => {
  mocks.reps.mockReturnValue({ data: reps.slice(0, 1) });
  render(<DealFormModal open onClose={vi.fn()} />);
  expect(screen.getByLabelText('Owner')).toHaveDisplayValue('Unassigned');
});

it('saves products and quantities with the negotiated monthly value', () => {
  render(<DealFormModal open onClose={vi.fn()} />);
  const change = (label: string, value: string) =>
    fireEvent.change(screen.getByLabelText(label), { target: { value } });
  change('Deal title', 'Service renewal');
  change('Billing', 'monthly');
  change('Monthly deal value', '75.50');
  fireEvent.click(screen.getByRole('button', { name: 'Add product' }));
  change('Product', 'Support seats');
  change('Quantity', '0');
  fireEvent.click(screen.getByRole('button', { name: 'Save' }));
  expect(mocks.create).not.toHaveBeenCalled();
  change('Quantity', '3');
  fireEvent.click(screen.getByRole('button', { name: 'Save' }));
  expect(mocks.create.mock.calls[0][0]).toMatchObject({
    billing: 'monthly',
    value: '75.50',
    products: { items: [{ name: 'Support seats', quantity: 3 }] },
  });
});
