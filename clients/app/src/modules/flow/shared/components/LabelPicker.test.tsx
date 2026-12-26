import React from 'react';
import { render, screen, fireEvent, waitFor } from '@testing-library/react';
import { describe, it, expect, vi, beforeEach } from 'vitest';
import { initTestI18n } from '../testing/i18n';
import { createEffectiveAccess } from '../../../../../test/effectiveAccess';

const flags = vi.hoisted(() => ({ labelCreate: true }));
vi.mock('@voxire/config', async (importOriginal) => ({
  ...(await importOriginal<typeof import('@voxire/config')>()),
  useFeatureFlag: (key: string) => (key === 'app.flow.labelCreate' ? flags.labelCreate : false),
}));
const labels = vi.hoisted(() => ({
  data: [] as Array<{ id: number; name: string; color: string }>,
}));
const createLabel = vi.hoisted(() => vi.fn());
vi.mock('../../features/tasks/useLabels', () => ({
  useLabels: () => ({ data: labels.data }),
  useCreateLabel: () => ({ mutate: createLabel, isPending: false }),
}));

const user = vi.hoisted(() => ({ effectiveAccess: undefined as unknown }));
vi.mock('../../../../shared/stores/userStore', () => ({
  useUserStore: (select: (state: { user: typeof user }) => unknown) => select({ user }),
}));

import LabelPicker from './LabelPicker';

const onChange = vi.fn();

function open(selectedIds: string[] = []) {
  render(
    <LabelPicker
      selectedIds={selectedIds}
      onChange={onChange}
      trigger={<button type="button">Add</button>}
    />
  );
  // Radix opens a dropdown on pointerdown, not click.
  fireEvent.pointerDown(screen.getByRole('button', { name: 'Add' }), { button: 0, ctrlKey: false });
}

beforeEach(async () => {
  vi.clearAllMocks();
  await initTestI18n();
  flags.labelCreate = true;
  user.effectiveAccess = createEffectiveAccess('flow', { permissions: ['flow:team:manage'] });
  labels.data = [
    { id: 8, name: 'Feature', color: '#3b82f6' },
    { id: 9, name: 'Bug', color: 'url(//x.example/a)' },
  ];
});

describe('LabelPicker (T-338)', () => {
  it('keeps open and builds on each tick', () => {
    open(['8']);
    fireEvent.click(screen.getByRole('menuitemcheckbox', { name: 'Bug' }));
    expect(onChange).toHaveBeenLastCalledWith(['8', '9']);
    fireEvent.click(screen.getByRole('menuitemcheckbox', { name: 'Feature' }));
    expect(onChange).toHaveBeenLastCalledWith(['9']);
    expect(screen.getByRole('textbox', { name: 'Search or create a label' })).toBeInTheDocument();
  });

  it('adds an existing label on Enter but never removes one', () => {
    open(['8']);
    const search = screen.getByRole('textbox', { name: 'Search or create a label' });
    fireEvent.change(search, { target: { value: ' feature ' } });
    expect(screen.queryByRole('menuitem', { name: /Create “/ })).toBeNull();
    fireEvent.keyDown(search, { key: 'Enter' });
    expect(onChange).not.toHaveBeenCalled();
    fireEvent.change(search, { target: { value: 'BUG' } });
    fireEvent.keyDown(search, { key: 'Enter' });
    expect(onChange).toHaveBeenCalledWith(['8', '9']);
  });

  it('creates a typed label with a colour and ticks it', async () => {
    createLabel.mockImplementation(
      (_v: unknown, opts: { onSuccess: (r: { label: { id: number } }) => void }) =>
        opts.onSuccess({ label: { id: 42 } })
    );
    open();
    const search = screen.getByRole('textbox', { name: 'Search or create a label' });
    expect(search).toHaveAttribute('maxLength', '100');
    fireEvent.change(search, { target: { value: 'Urgent' } });
    fireEvent.click(screen.getByRole('menuitemradio', { name: 'Choose color #22c55e' }));
    fireEvent.keyDown(search, { key: 'Enter' });
    expect(createLabel).toHaveBeenCalledWith(
      { name: 'Urgent', color: '#22c55e' },
      expect.anything()
    );
    await waitFor(() => expect(onChange).toHaveBeenCalledWith(['42']));
  });

  it('only selects when app.flow.labelCreate is off', () => {
    flags.labelCreate = false;
    open();
    const search = screen.getByRole('textbox', { name: 'Search labels' });
    fireEvent.change(search, { target: { value: 'Urgent' } });
    expect(screen.queryByRole('menuitem', { name: /Create “/ })).toBeNull();
    fireEvent.keyDown(search, { key: 'Enter' });
    expect(createLabel).not.toHaveBeenCalled();
  });

  it('only selects for a member who does not manage the Work team', () => {
    user.effectiveAccess = createEffectiveAccess('flow', {
      permissions: ['flow:tasks:edit', 'flow:projects:edit'],
    });
    open();
    const search = screen.getByRole('textbox', { name: 'Search labels' });
    fireEvent.change(search, { target: { value: 'Urgent' } });
    expect(screen.queryByRole('menuitem', { name: /Create “/ })).toBeNull();
    fireEvent.keyDown(search, { key: 'Enter' });
    expect(createLabel).not.toHaveBeenCalled();
  });

  it('never paints a stored colour that is not a hex', () => {
    open();
    const dot = screen.getByRole('menuitemcheckbox', { name: 'Bug' }).querySelector('span');
    expect(dot?.getAttribute('style')).not.toContain('url(');
    expect(dot?.style.backgroundColor).toBe('var(--flow-text-dim)');
  });
});
