import { fireEvent, render, screen } from '@testing-library/react';
import userEvent from '@testing-library/user-event';
import { useState } from 'react';
import { describe, expect, it } from 'vitest';
import FormDialog from './FormDialog';

function Page() {
  const [open, setOpen] = useState(false);
  return (
    <>
      <button type="button" onClick={() => setOpen(true)}>
        New Brand
      </button>
      <FormDialog open={open} title="New Brand form" onClose={() => setOpen(false)}>
        <input aria-label="Name" />
        <button type="button">Create</button>
      </FormDialog>
    </>
  );
}

async function openForm() {
  render(<Page />);
  const opener = screen.getByRole('button', { name: 'New Brand' });
  await userEvent.click(opener);
  return { opener, dialog: screen.getByRole('dialog', { name: 'New Brand form' }) };
}

describe('FormDialog', () => {
  it('starts on the card, not on a field', async () => {
    const { dialog } = await openForm();
    expect(dialog).toHaveFocus();
  });

  it('closes on Escape and gives focus back to the button that opened it', async () => {
    const { opener } = await openForm();
    await userEvent.keyboard('{Escape}');
    expect(screen.queryByRole('dialog')).not.toBeInTheDocument();
    expect(opener).toHaveFocus();
  });

  it('closes on a press beside the card, not on one inside it', async () => {
    const { dialog } = await openForm();
    await userEvent.click(dialog);
    expect(dialog).toBeInTheDocument();
    fireEvent.click(dialog.parentElement as HTMLElement);
    expect(dialog).not.toBeInTheDocument();
  });

  it('opens in the page container, outside the part that slides in', async () => {
    render(
      <main id="main-content">
        <div data-testid="sliding-page">
          <Page />
        </div>
      </main>
    );
    await userEvent.click(screen.getByRole('button', { name: 'New Brand' }));
    const dialog = screen.getByRole('dialog', { name: 'New Brand form' });
    expect(screen.getByRole('main')).toContainElement(dialog);
    expect(screen.getByTestId('sliding-page')).not.toContainElement(dialog);
  });

  it('keeps Tab inside, in both directions', async () => {
    await openForm();
    const name = screen.getByLabelText('Name');
    const create = screen.getByRole('button', { name: 'Create' });
    await userEvent.tab({ shift: true });
    expect(create).toHaveFocus();
    await userEvent.tab();
    expect(name).toHaveFocus();
  });
});
