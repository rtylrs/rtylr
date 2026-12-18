import { act, fireEvent, render, screen } from '@testing-library/react';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { notifyBusinessMismatch, resetBusinessContextForTests } from '@voxire/api';
import { BusinessMismatchPrompt } from './BusinessMismatchPrompt';

describe('POS BusinessMismatchPrompt', () => {
  beforeEach(() => {
    resetBusinessContextForTests();
  });

  afterEach(() => {
    resetBusinessContextForTests();
  });

  it('shows a blocking reload dialog when a business mismatch occurs', async () => {
    const onReload = vi.fn();
    render(<BusinessMismatchPrompt onReload={onReload} />);

    expect(screen.queryByRole('alertdialog')).toBeNull();

    act(() => {
      notifyBusinessMismatch({
        reason: 'server_conflict',
        expectedBusinessId: '101',
        actualBusinessId: '202',
      });
    });

    expect(await screen.findByRole('alertdialog')).toBeTruthy();
    fireEvent.click(screen.getByRole('button', { name: /reload pos/i }));
    expect(onReload).toHaveBeenCalledTimes(1);
  });
});
