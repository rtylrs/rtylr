import React from 'react';
import { render, screen, fireEvent, within } from '@testing-library/react';
import { QueryClient, QueryClientProvider } from '@tanstack/react-query';
import { describe, it, expect, vi, beforeEach } from 'vitest';
import { toast } from 'sonner';
import { initTestI18n } from '../../../shared/testing/i18n';

vi.mock('sonner', () => ({ toast: { error: vi.fn(), success: vi.fn() } }));
const flags = vi.hoisted(() => ({ labelCreate: true }));
vi.mock('@voxire/config', async (importOriginal) => ({
  ...(await importOriginal<typeof import('@voxire/config')>()),
  useFeatureFlag: (key: string) => (key === 'app.flow.labelCreate' ? flags.labelCreate : false),
}));
const labels = vi.hoisted(() => ({
  data: [] as Array<{ id: number; name: string; color: string }>,
}));
const update = vi.hoisted(() => vi.fn());
vi.mock('../../tasks/useLabels', () => ({
  useLabels: () => ({ data: labels.data, isLoading: false }),
  useCreateLabel: () => ({ mutate: vi.fn(), isPending: false }),
  useDeleteLabel: () => ({ mutate: vi.fn(), isPending: false }),
  useUpdateLabel: () => ({ mutate: update, isPending: false }),
}));

import { LabelsSection } from './LabelsSection';

const renderSection = (canManage: boolean) =>
  render(
    <QueryClientProvider client={new QueryClient()}>
      <LabelsSection canManage={canManage} />
    </QueryClientProvider>
  );

beforeEach(async () => {
  vi.clearAllMocks();
  await initTestI18n();
  flags.labelCreate = true;
  labels.data = [
    { id: 5, name: 'Bug', color: '#ef4444' },
    { id: 6, name: 'Feature', color: '#3b82f6' },
  ];
});

describe('LabelsSection (T-338)', () => {
  it('shows a viewer the labels but no way to create, rename or delete them', () => {
    renderSection(false);
    expect(screen.getByText('Bug')).toBeInTheDocument();
    expect(screen.queryByRole('button', { name: 'Create label' })).toBeNull();
    expect(screen.queryByRole('button', { name: 'Edit Bug' })).toBeNull();
    expect(screen.queryByRole('button', { name: 'Delete label' })).toBeNull();
    expect(screen.getByText(/can change labels/)).toBeInTheDocument();
  });

  it('keeps rename behind app.flow.labelCreate', () => {
    flags.labelCreate = false;
    renderSection(true);
    expect(screen.getAllByRole('button', { name: 'Delete label' })).toHaveLength(2);
    expect(screen.queryByRole('button', { name: 'Edit Bug' })).toBeNull();
  });

  it('renames and recolours, refusing a name another label has', () => {
    renderSection(true);
    fireEvent.click(screen.getByRole('button', { name: 'Edit Bug' }));
    const name = screen.getByRole('textbox', { name: 'Label name' });
    expect(name).toHaveAttribute('maxLength', '100');

    fireEvent.change(name, { target: { value: ' feature ' } });
    fireEvent.keyDown(name, { key: 'Enter' });
    expect(update).not.toHaveBeenCalled();
    expect(toast.error).toHaveBeenCalledWith('A label named “Feature” already exists.');

    fireEvent.change(name, { target: { value: 'Defect' } });
    const row = within(name.parentElement as HTMLElement);
    fireEvent.click(row.getByRole('button', { name: 'Choose color #22c55e' }));
    fireEvent.keyDown(name, { key: 'Enter' });
    expect(update).toHaveBeenCalledWith(
      { id: 5, name: 'Defect', color: '#22c55e' },
      expect.anything()
    );
  });

  it('paints a stored colour only when it is a hex', () => {
    labels.data = [{ id: 7, name: 'Odd', color: 'url(//x.example/a)' }];
    renderSection(true);
    const dot = screen.getByText('Odd').previousElementSibling as HTMLElement;
    expect(dot.style.backgroundColor).toBe('var(--flow-text-dim)');
  });
});
