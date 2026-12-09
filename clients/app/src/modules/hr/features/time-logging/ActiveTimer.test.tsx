import React from 'react';
import { render, screen, act, fireEvent } from '@testing-library/react';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { resetBusinessContextForTests } from '@voxire/api';

vi.mock('react-i18next', () => ({
  useTranslation: () => ({ t: (key: string) => key }),
}));

import ActiveTimer from './ActiveTimer';

const TIMER_KEY = 'rtylr:hr:active-timer';
const BIZ_A_KEY = `${TIMER_KEY}:101`;

function setTokenCookie(businessId: number): void {
  const payload = btoa(JSON.stringify({ user_id: 1, business_id: businessId }))
    .replace(/\+/g, '-')
    .replace(/\//g, '_')
    .replace(/=+$/, '');
  document.cookie = `token=eyJhbGciOiJub25lIn0.${payload}.sig; path=/`;
}

function clearTokenCookie(): void {
  document.cookie = 'token=; Expires=Thu, 01 Jan 1970 00:00:00 GMT; Max-Age=0; path=/';
}

const storedRecord = (description = 'Writing tests'): string =>
  JSON.stringify({ startedAt: Date.now(), description });

describe('ActiveTimer', () => {
  beforeEach(() => {
    localStorage.clear();
    clearTokenCookie();
    resetBusinessContextForTests();
    setTokenCookie(101);
    vi.useFakeTimers();
  });

  afterEach(() => {
    vi.useRealTimers();
    clearTokenCookie();
    resetBusinessContextForTests();
  });

  // The record lives in localStorage, so another tab's Stop removes it without
  // telling this one. The interval used to ignore the missing record and leave
  // the running card up with a Stop button that did nothing.
  it('returns to the idle input when the stored record disappears', () => {
    localStorage.setItem(BIZ_A_KEY, storedRecord());
    render(<ActiveTimer onStop={vi.fn()} />);

    expect(screen.getByText('hrTimeLogging.stopTimer')).toBeInTheDocument();

    localStorage.removeItem(BIZ_A_KEY);
    act(() => {
      vi.advanceTimersByTime(1000);
    });

    expect(screen.queryByText('hrTimeLogging.stopTimer')).not.toBeInTheDocument();
    expect(screen.getByText('hrTimeLogging.startTimer')).toBeInTheDocument();
  });

  it('reconciles on the storage event without waiting for the next tick', () => {
    localStorage.setItem(BIZ_A_KEY, storedRecord());
    render(<ActiveTimer onStop={vi.fn()} />);

    localStorage.removeItem(BIZ_A_KEY);
    act(() => {
      window.dispatchEvent(new StorageEvent('storage', { key: BIZ_A_KEY }));
    });

    expect(screen.queryByText('hrTimeLogging.stopTimer')).not.toBeInTheDocument();
    expect(screen.getByText('hrTimeLogging.startTimer')).toBeInTheDocument();
  });

  it('clears the running card when Stop finds the record already gone', () => {
    localStorage.setItem(BIZ_A_KEY, storedRecord());
    render(<ActiveTimer onStop={vi.fn()} />);

    localStorage.removeItem(BIZ_A_KEY);
    fireEvent.click(screen.getByText('hrTimeLogging.stopTimer'));

    expect(screen.queryByText('hrTimeLogging.stopTimer')).not.toBeInTheDocument();
    expect(screen.getByText('hrTimeLogging.startTimer')).toBeInTheDocument();
  });

  it('isolates running timers between Business A and Business B so a Business A timer never prefills Business B', () => {
    const onStopA = vi.fn();
    const { unmount } = render(<ActiveTimer onStop={onStopA} />);

    fireEvent.change(screen.getByPlaceholderText('hrTimeLogging.timerDescription'), {
      target: { value: 'Business A shift work' },
    });
    fireEvent.click(screen.getByText('hrTimeLogging.startTimer'));

    expect(localStorage.getItem(BIZ_A_KEY)).toContain('Business A shift work');
    expect(localStorage.getItem(TIMER_KEY)).toBeNull();
    unmount();

    // Switch token cookie to Business B: Business A's timer must not appear or stop into B.
    setTokenCookie(202);
    const onStopB = vi.fn();
    render(<ActiveTimer onStop={onStopB} />);

    expect(screen.queryByText('hrTimeLogging.stopTimer')).not.toBeInTheDocument();
    expect(screen.getByText('hrTimeLogging.startTimer')).toBeInTheDocument();
    expect(onStopB).not.toHaveBeenCalled();
    expect(localStorage.getItem(BIZ_A_KEY)).toContain('Business A shift work');
  });
});
