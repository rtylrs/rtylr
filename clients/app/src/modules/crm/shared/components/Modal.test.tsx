import { act, createEvent, fireEvent, render, screen } from '@testing-library/react';
import { afterEach, describe, expect, it, vi } from 'vitest';

vi.mock('react-i18next', () => ({
  useTranslation: () => ({ t: (key: string) => key }),
}));

import { ConfirmModal } from './ui';

/** A finger that lands at `landedAt`, handled when the phone's clock says `handledAt`. */
function tap(target: HTMLElement, landedAt: number, handledAt: number): void {
  const down = createEvent.pointerDown(target, { pointerType: 'touch' });
  Object.defineProperty(down, 'pointerType', { value: 'touch' });
  Object.defineProperty(down, 'timeStamp', { value: landedAt });
  vi.spyOn(performance, 'now').mockReturnValue(handledAt);
  fireEvent(target, down);
  fireEvent.click(target, { detail: 1 });
}

function openAt(time: number): { confirm: HTMLElement; onConfirm: ReturnType<typeof vi.fn> } {
  vi.spyOn(performance, 'now').mockReturnValue(time);
  const onConfirm = vi.fn();
  act(() => {
    render(<ConfirmModal open onClose={vi.fn()} onConfirm={onConfirm} title="Delete it?" />);
  });
  return { confirm: screen.getByText('crmCommon.confirm'), onConfirm };
}

afterEach(() => {
  vi.restoreAllMocks();
});

describe('the second tap of a double tap on a CRM dialog', () => {
  it('is ignored even when a busy phone handles it late', () => {
    const { confirm, onConfirm } = openAt(1000);
    tap(confirm, 1150, 1900);
    expect(onConfirm).not.toHaveBeenCalled();
  });

  it('does not block a click that follows without a finger', () => {
    const { confirm, onConfirm } = openAt(1000);
    tap(confirm, 1150, 1150);
    expect(onConfirm).not.toHaveBeenCalled();
    fireEvent.click(confirm, { detail: 1 });
    expect(onConfirm).toHaveBeenCalledTimes(1);
  });

  it('lets a later tap through', () => {
    const { confirm, onConfirm } = openAt(1000);
    tap(confirm, 1600, 1600);
    expect(onConfirm).toHaveBeenCalledTimes(1);
  });
});
