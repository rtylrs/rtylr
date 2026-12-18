// @vitest-environment happy-dom
import React from 'react';
import { beforeEach, describe, expect, it, vi } from 'vitest';
import { act, fireEvent, render, screen, waitFor } from '@testing-library/react';

vi.mock('react-i18next', async (importOriginal) => ({
  ...(await importOriginal<typeof import('react-i18next')>()),
  useTranslation: () => ({
    t: (key: string, options?: Record<string, unknown>) =>
      options ? `${key}|${JSON.stringify(options)}` : key,
  }),
}));

import SubtaskList from './SubtaskList';

const subtasks = [
  { id: 's1', taskId: 't1', title: 'Write copy', completed: false },
  { id: 's2', taskId: 't1', title: 'Ship it', completed: true },
];

const handlers = {
  onToggle: vi.fn(),
  onAdd: vi.fn(),
  onOpen: vi.fn(),
  onRename: vi.fn(),
  onDelete: vi.fn(),
};

const openMenu = async (title: string): Promise<void> => {
  const trigger = screen.getByRole('button', {
    name: `flow.taskDetail.subtaskMenu|${JSON.stringify({ title })}`,
  });
  // Radix opens its menu on pointerdown, not click.
  fireEvent.pointerDown(trigger, { button: 0, ctrlKey: false, pointerType: 'mouse' });
  await screen.findByRole('menu');
};

describe('SubtaskList row actions (T-353)', () => {
  beforeEach(() => {
    vi.clearAllMocks();
  });

  it('toggles only from the checkbox, and opens the subtask from its title', () => {
    render(<SubtaskList subtasks={subtasks} {...handlers} />);

    fireEvent.click(screen.getByRole('button', { name: 'Write copy' }));
    expect(handlers.onOpen).toHaveBeenCalledWith('s1');
    expect(handlers.onToggle).not.toHaveBeenCalled();

    const box = screen.getByRole('checkbox', {
      name: `flow.taskDetail.subtaskToggle|${JSON.stringify({ title: 'Write copy' })}`,
    });
    expect(box.getAttribute('aria-checked')).toBe('false');
    fireEvent.click(box);
    expect(handlers.onToggle).toHaveBeenCalledWith('s1');
    expect(handlers.onOpen).toHaveBeenCalledTimes(1);
  });

  it('renames inline: Enter saves the trimmed title, Escape discards', async () => {
    render(<SubtaskList subtasks={subtasks} {...handlers} />);

    await openMenu('Write copy');
    fireEvent.click(screen.getByRole('menuitem', { name: 'flow.taskDetail.subtaskRename' }));
    const input = await screen.findByRole('textbox', {
      name: 'flow.taskDetail.subtaskRenameLabel',
    });
    await waitFor(() => expect(document.activeElement).toBe(input));
    fireEvent.change(input, { target: { value: '  Write better copy  ' } });
    fireEvent.keyDown(input, { key: 'Enter' });
    expect(handlers.onRename).toHaveBeenCalledWith('s1', 'Write better copy');

    await openMenu('Ship it');
    fireEvent.click(screen.getByRole('menuitem', { name: 'flow.taskDetail.subtaskRename' }));
    const second = await screen.findByRole('textbox', {
      name: 'flow.taskDetail.subtaskRenameLabel',
    });
    fireEvent.change(second, { target: { value: 'Something else' } });
    fireEvent.keyDown(second, { key: 'Escape' });
    expect(handlers.onRename).toHaveBeenCalledTimes(1);
    expect(
      screen.queryByRole('textbox', { name: 'flow.taskDetail.subtaskRenameLabel' })
    ).toBeNull();
  });

  it('does not save an unchanged or empty title', async () => {
    render(<SubtaskList subtasks={subtasks} {...handlers} />);

    await openMenu('Write copy');
    fireEvent.click(screen.getByRole('menuitem', { name: 'flow.taskDetail.subtaskRename' }));
    const input = await screen.findByRole('textbox', {
      name: 'flow.taskDetail.subtaskRenameLabel',
    });
    fireEvent.change(input, { target: { value: '   ' } });
    act(() => input.blur());
    expect(handlers.onRename).not.toHaveBeenCalled();
  });

  it('deletes only after the confirm dialog', async () => {
    render(<SubtaskList subtasks={subtasks} {...handlers} />);

    await openMenu('Write copy');
    fireEvent.click(screen.getByRole('menuitem', { name: 'flowCommon.delete' }));
    const dialog = await screen.findByRole('dialog');
    expect(handlers.onDelete).not.toHaveBeenCalled();
    expect(dialog.textContent).toContain('Write copy');

    const confirm = Array.from(dialog.querySelectorAll('button')).find(
      (b) => b.textContent === 'flowCommon.delete'
    );
    expect(confirm).toBeDefined();
    fireEvent.click(confirm as HTMLButtonElement);
    expect(handlers.onDelete).toHaveBeenCalledWith('s1');
  });

  it('shows no row menu and no title link when read-only or unwired', () => {
    const { rerender } = render(<SubtaskList subtasks={subtasks} {...handlers} disabled />);
    expect(screen.queryByRole('button', { name: /subtaskMenu/ })).toBeNull();

    rerender(<SubtaskList subtasks={subtasks} onToggle={vi.fn()} onAdd={vi.fn()} />);
    expect(screen.queryByRole('button', { name: /subtaskMenu/ })).toBeNull();
    expect(screen.queryByRole('button', { name: 'Write copy' })).toBeNull();
    expect(screen.getByText('Write copy')).toBeTruthy();
  });
});

describe('SubtaskList where no task can be added', () => {
  it('drops the add field and keeps the rows editable', () => {
    render(<SubtaskList subtasks={subtasks} {...handlers} canAdd={false} />);

    expect(
      screen.queryByPlaceholderText('flow.taskDetail.subtaskAddPlaceholder')
    ).not.toBeInTheDocument();
    fireEvent.click(screen.getAllByRole('checkbox')[0]);
    expect(handlers.onToggle).toHaveBeenCalledWith('s1');
  });
});
