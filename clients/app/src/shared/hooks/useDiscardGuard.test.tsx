import { useState } from 'react';
import path from 'node:path';
import { render, screen, waitFor } from '@testing-library/react';
import userEvent from '@testing-library/user-event';
import { beforeAll, describe, expect, it, vi } from 'vitest';
import { initTestI18nFrom } from '../../../test/i18nTestInstance';
import { useDiscardGuard } from './useDiscardGuard';

beforeAll(() => initTestI18nFrom(path.resolve(__dirname, '../../locales')));

const Form = ({ onDiscard }: { onDiscard: () => void }) => {
  const [text, setText] = useState('');
  const { requestClose, discardPrompt } = useDiscardGuard({
    hasInput: () => text !== '',
    onDiscard,
  });
  return (
    <>
      <input
        aria-label="Name"
        value={text}
        onChange={(event) => setText(event.target.value)}
        onKeyDown={(event) => event.key === 'Escape' && requestClose()}
      />
      <button onClick={requestClose}>Close</button>
      {discardPrompt}
    </>
  );
};

describe('useDiscardGuard', () => {
  it('closes at once when nothing was typed', async () => {
    const onDiscard = vi.fn();
    render(<Form onDiscard={onDiscard} />);
    await userEvent.click(screen.getByRole('button', { name: 'Close' }));
    expect(onDiscard).toHaveBeenCalledOnce();
    expect(screen.queryByRole('dialog')).toBeNull();
  });

  it('asks first, and keeps the text when the person goes on editing', async () => {
    const onDiscard = vi.fn();
    render(<Form onDiscard={onDiscard} />);
    await userEvent.type(screen.getByLabelText('Name'), 'Oat milk');
    await userEvent.click(screen.getByRole('button', { name: 'Close' }));
    expect(screen.getByRole('dialog', { name: 'Discard what you typed?' })).toBeInTheDocument();
    expect(onDiscard).not.toHaveBeenCalled();

    await userEvent.click(screen.getByRole('button', { name: 'Keep editing' }));
    await waitFor(() => expect(screen.queryByRole('dialog')).toBeNull());
    expect(onDiscard).not.toHaveBeenCalled();
    expect(screen.getByLabelText('Name')).toHaveValue('Oat milk');
  });

  it('goes back to the field the person was in', async () => {
    render(<Form onDiscard={vi.fn()} />);
    const input = screen.getByLabelText('Name');
    await userEvent.type(input, 'Oat milk{Escape}');
    await userEvent.click(screen.getByRole('button', { name: 'Keep editing' }));
    await waitFor(() => expect(input).toHaveFocus());
  });

  it('goes back to the field, not to the button that was pressed', async () => {
    render(<Form onDiscard={vi.fn()} />);
    const input = screen.getByLabelText('Name');
    await userEvent.type(input, 'Oat milk');
    await userEvent.click(screen.getByRole('button', { name: 'Close' }));
    await userEvent.click(screen.getByRole('button', { name: 'Keep editing' }));
    await waitFor(() => expect(input).toHaveFocus());
  });

  it('throws the text away only after Discard', async () => {
    const onDiscard = vi.fn();
    render(<Form onDiscard={onDiscard} />);
    await userEvent.type(screen.getByLabelText('Name'), 'Oat milk');
    await userEvent.click(screen.getByRole('button', { name: 'Close' }));
    await userEvent.click(screen.getByRole('button', { name: 'Discard' }));
    await waitFor(() => expect(onDiscard).toHaveBeenCalledOnce());
    expect(screen.queryByRole('dialog')).toBeNull();
  });
});
