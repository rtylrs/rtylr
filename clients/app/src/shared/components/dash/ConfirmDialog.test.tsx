import { act, fireEvent, render, screen } from '@testing-library/react';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';

vi.mock('react-i18next', () => ({
  useTranslation: () => ({ t: (key: string) => key }),
}));

import { ConfirmDialog } from './ConfirmDialog';

const press = (name: string) => fireEvent.click(screen.getByRole('button', { name }));
const wait = (ms: number) => act(() => vi.advanceTimersByTimeAsync(ms));

describe('ConfirmDialog', () => {
  const onConfirm = vi.fn<() => Promise<void>>();
  const onOpenChange = vi.fn();
  const show = (guardTaps?: boolean) =>
    render(
      <ConfirmDialog
        open
        onOpenChange={onOpenChange}
        title="Delete it?"
        confirmLabel="Delete"
        cancelLabel="Keep"
        guardTaps={guardTaps}
        onConfirm={onConfirm}
      />
    );

  beforeEach(() => {
    vi.useFakeTimers();
    onConfirm.mockReset().mockResolvedValue(undefined);
    onOpenChange.mockReset();
  });

  afterEach(() => {
    vi.useRealTimers();
  });

  it('opens on the safe button', async () => {
    show();
    await wait(0);
    expect(screen.getByRole('button', { name: 'Keep' })).toHaveFocus();
  });

  it('answers once however often the button is pressed', async () => {
    show();
    press('Delete');
    press('Delete');
    await wait(0);
    expect(onConfirm).toHaveBeenCalledTimes(1);
    expect(onOpenChange).toHaveBeenCalledTimes(1);
  });

  it('takes an answer at once when taps are not guarded', async () => {
    show();
    press('Delete');
    await wait(0);
    expect(onConfirm).toHaveBeenCalledTimes(1);
  });

  it('ignores both buttons right after it opened when taps are guarded', async () => {
    show(true);
    press('Delete');
    press('Keep');
    await wait(400);
    press('Delete');
    await wait(0);
    expect(onConfirm).not.toHaveBeenCalled();
    expect(onOpenChange).not.toHaveBeenCalled();

    await wait(200);
    press('Delete');
    await wait(0);
    expect(onConfirm).toHaveBeenCalledTimes(1);
    expect(onOpenChange).toHaveBeenCalledWith(false);
  });

  it('lets Escape close it at once, guarded or not', () => {
    show(true);
    fireEvent.keyDown(screen.getByRole('dialog'), { key: 'Escape' });
    expect(onOpenChange).toHaveBeenCalledWith(false);
    expect(onConfirm).not.toHaveBeenCalled();
  });

  it('stays open until a guarded answer is done', async () => {
    let finish = () => {};
    onConfirm.mockReturnValue(new Promise((resolve) => (finish = resolve)));
    show(true);
    await wait(600);
    press('Delete');
    fireEvent.keyDown(screen.getByRole('dialog'), { key: 'Escape' });
    press('Keep');
    expect(onOpenChange).not.toHaveBeenCalled();

    finish();
    await wait(0);
    expect(onOpenChange).toHaveBeenCalledTimes(1);
    expect(onOpenChange).toHaveBeenCalledWith(false);
  });
});
