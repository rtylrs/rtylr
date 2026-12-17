import { fireEvent, render, screen } from '@testing-library/react';
import userEvent from '@testing-library/user-event';
import { beforeEach, describe, expect, it, vi } from 'vitest';
import { Dialog, DialogContent, DialogTitle } from '@voxire/ui';
import { initTestI18n } from '../testing/i18n';
import { useFlowStore } from '../stores/flowStore';
import ProjectSelect from './ProjectSelect';

const onDialogChange = vi.fn();
const onChange = vi.fn();

beforeEach(async () => {
  vi.clearAllMocks();
  await initTestI18n();
  useFlowStore.setState({
    projects: [{ id: '12', name: 'Menu refresh', color: '#8b5cf6' }] as ReturnType<
      typeof useFlowStore.getState
    >['projects'],
  });
  render(
    <Dialog open onOpenChange={onDialogChange}>
      <DialogContent>
        <DialogTitle>New task</DialogTitle>
        <ProjectSelect value="" onChange={onChange} allowPersonal />
        <button type="button">High priority</button>
      </DialogContent>
    </Dialog>
  );
});

const trigger = () => screen.getByRole('button', { name: /personal/i, expanded: undefined });

describe('ProjectSelect inside a dialog', () => {
  it('closes only the list on Escape and puts focus back on the control', async () => {
    const control = trigger();
    await userEvent.click(control);
    expect(screen.getByText('Menu refresh')).toBeInTheDocument();

    await userEvent.keyboard('{Escape}');
    expect(screen.queryByText('Menu refresh')).toBeNull();
    expect(onDialogChange).not.toHaveBeenCalled();
    expect(control).toHaveFocus();

    await userEvent.keyboard('{Escape}');
    expect(onDialogChange).toHaveBeenCalledWith(false);
  });

  it('closes the list when something else in the dialog is clicked', async () => {
    await userEvent.click(trigger());
    await userEvent.click(screen.getByRole('button', { name: 'High priority' }));
    expect(screen.queryByText('Menu refresh')).toBeNull();
    expect(onDialogChange).not.toHaveBeenCalled();
  });

  it('still picks a project from the open list', async () => {
    await userEvent.click(trigger());
    fireEvent.mouseDown(screen.getByText('Menu refresh'));
    fireEvent.click(screen.getByText('Menu refresh'));
    expect(onChange).toHaveBeenCalledWith('12');
    expect(screen.queryByText('Menu refresh')).toBeNull();
  });
});
