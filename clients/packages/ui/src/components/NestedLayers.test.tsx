import React from 'react';
import { describe, it, expect, vi } from 'vitest';
import { act, fireEvent, render, screen } from '@testing-library/react';
import {
  Dialog,
  DialogContent,
  DialogTitle,
  DropdownMenu,
  DropdownMenuContent,
  DropdownMenuItem,
  DropdownMenuTrigger,
} from '../index';

// Dialog, DropdownMenu and Popover must resolve to the same focus-scope and
// dismissable-layer packages. When they were on different minor versions, a
// menu opened inside a dialog lost focus to the dialog's trap (its search
// field could not be typed into) and Escape closed the dialog with the menu.
describe('a menu inside a dialog', () => {
  function renderMenuInDialog(onDialogChange: (open: boolean) => void) {
    render(
      <Dialog open onOpenChange={onDialogChange}>
        <DialogContent>
          <DialogTitle>New task</DialogTitle>
          <DropdownMenu>
            <DropdownMenuTrigger>Labels</DropdownMenuTrigger>
            <DropdownMenuContent>
              <input aria-label="Search labels" />
              <DropdownMenuItem>Bug</DropdownMenuItem>
            </DropdownMenuContent>
          </DropdownMenu>
        </DialogContent>
      </Dialog>
    );
    fireEvent.pointerDown(screen.getByRole('button', { name: 'Labels' }), {
      button: 0,
      ctrlKey: false,
    });
  }

  it('lets a field in the menu keep focus', async () => {
    renderMenuInDialog(vi.fn());
    const search = await screen.findByRole('textbox', { name: 'Search labels' });
    act(() => search.focus());
    expect(document.activeElement).toBe(search);
  });

  it('closes only the menu on Escape', async () => {
    const onDialogChange = vi.fn();
    renderMenuInDialog(onDialogChange);
    const item = await screen.findByRole('menuitem', { name: 'Bug' });
    fireEvent.keyDown(item, { key: 'Escape' });
    expect(screen.queryByRole('menuitem', { name: 'Bug' })).toBeNull();
    expect(onDialogChange).not.toHaveBeenCalled();
    expect(screen.getByRole('dialog')).toBeInTheDocument();
  });
});
