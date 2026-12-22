import React from 'react';
import { act, cleanup, fireEvent, render, screen, waitFor } from '@testing-library/react';
import { Toaster } from 'sonner';
import { switchLanguage } from '../../test/i18n';
import { afterEach, beforeEach, describe, expect, it } from 'vitest';
import { useEmployeeSessionStore } from '../../shared/stores/employeeSessionStore';
import { useSessionCloseQueueStore } from '../../shared/stores/sessionCloseQueueStore';
import { countDifferences } from './closeCounts';
import { useCloseCountNotices } from './useCloseCountNotices';

const Notices = (): null => {
  useCloseCountNotices();
  return null;
};

const Till = (): React.JSX.Element => {
  useCloseCountNotices();
  return <Toaster />;
};

const store = useSessionCloseQueueStore;

const signIn = (id: string, role = 'cashier'): void => {
  useEmployeeSessionStore.setState({
    isActive: true,
    employee: {
      id,
      posUserId: id,
      locationId: 4,
      name: `Person ${id}`,
      role,
      capabilities: { canVoid: false, canRefund: false, canOpenDrawer: true, canApplyDiscount: false, maxDiscountPct: 0 },
    },
  });
};

const OTHER_COUNT = [{ currency: 'USD', sent: 150, recorded: 90 }];
const bySara = (countedAt = new Date().toISOString()) => ({ userId: '7', cashierName: 'Sara', countedAt });
const TITLE = 'This register was already closed with another count';

beforeEach(() => {
  store.setState({ queue: [], countNotices: [], replayNotices: [] });
  signIn('7');
});

afterEach(async () => {
  cleanup();
  await switchLanguage('en');
});

describe('whose count a notice is about', () => {
  it('says who counted and when', async () => {
    const at = new Date();
    at.setHours(18, 2);
    act(() => store.getState().addCountNotice(OTHER_COUNT, bySara(at.toISOString())));
    render(<Till />);
    expect(await screen.findByText(/Count by .Sara., .06:02 PM.: .\$150\.00./)).toBeTruthy();
  });

  it('says the day too when it was not today', async () => {
    act(() => store.getState().addCountNotice(OTHER_COUNT, bySara('2026-01-05T16:02:00.000Z')));
    render(<Till />);
    expect(await screen.findByText(/Count by .Sara., .1\/5\/2026, /)).toBeTruthy();
  });

  it.each([
    ['another cashier', '8', 'cashier', false],
    ['a manager', '9', 'manager', true],
    ['an admin', '10', 'admin', true],
    ['the owner', '11', 'owner', true],
    ['the cashier who counted', '7', 'cashier', true],
  ])('tells %s (%s, %s) or not: %s', async (_who, id, role, shown) => {
    act(() => store.getState().addCountNotice(OTHER_COUNT, bySara()));
    signIn(id, role);
    render(<Till />);
    if (shown) expect(await screen.findByText(TITLE)).toBeTruthy();
    else await expect(screen.findByText(TITLE, {}, { timeout: 200 })).rejects.toThrow();
    expect(store.getState().countNotices).toHaveLength(1);
  });

  it('leaves the screen when the person signs out, and is there for them again', async () => {
    act(() => store.getState().addCountNotice(OTHER_COUNT, bySara()));
    const Screen = ({ signedIn }: { signedIn: boolean }): React.JSX.Element => (
      <>
        {signedIn && <Notices />}
        <Toaster />
      </>
    );
    const { rerender } = render(<Screen signedIn />);
    expect(await screen.findByText(TITLE)).toBeTruthy();
    rerender(<Screen signedIn={false} />);
    await waitFor(() => expect(screen.queryByText(TITLE)).toBeNull());
    expect(store.getState().countNotices).toHaveLength(1);
    rerender(<Screen signedIn />);
    expect(await screen.findByText(TITLE)).toBeTruthy();
  });
});

describe('a close the server had already recorded with another count', () => {
  it('shows both counts until the cashier dismisses them, also after a reload', async () => {
    act(() =>
      store.getState().addCountNotice([
        { currency: 'USD', sent: 150, recorded: 90 },
        { currency: 'LBP', sent: 5000, recorded: null },
      ])
    );
    const { unmount } = render(<Till />);
    const text = /The server has .\$90\.00. · LBP not counted\. Count sent from this till: .\$150\.00. · .LBP.5,000/;
    expect(await screen.findByText(text)).toBeTruthy();
    unmount();

    render(<Till />);
    expect(await screen.findByText(text)).toBeTruthy();
    fireEvent.click(screen.getByRole('button', { name: 'OK' }));
    await waitFor(() => expect(store.getState().countNotices).toEqual([]));
    await waitFor(() => expect(screen.queryByText(text)).toBeNull());
  });

  it.each([
    ['ar', 'أُغلقت هذه الجلسة من قبل بمبلغ معدود مختلف'],
    ['fr', 'Cette caisse était déjà clôturée avec un autre comptage'],
  ] as const)('is written in %s too', async (language, title) => {
    await switchLanguage(language);
    act(() => store.getState().addCountNotice([{ currency: 'USD', sent: 150, recorded: 90 }]));
    render(<Till />);
    expect(await screen.findByText(title)).toBeTruthy();
  });

  it('survives Clear, which only empties the queue', () => {
    store.getState().addCountNotice([{ currency: 'USD', sent: 150, recorded: 90 }]);
    store.getState().clear();
    expect(store.getState().countNotices).toHaveLength(1);
  });

  it('compares each currency, and takes one left out on both sides as the same', () => {
    const sent = { id: '10', closingFloat: 3.075, counts: [{ currency: 'LBP', counted: 895000 }] };
    expect(
      countDifferences(sent, [
        { currency: 'KWD', expected: 3, counted: 3.075 },
        { currency: 'LBP', expected: 0, counted: 895000 },
        { currency: 'EUR', expected: 5 },
      ])
    ).toEqual([]);
    expect(countDifferences(sent, [{ currency: 'KWD', expected: 3, counted: 3.074 }])).toEqual([
      { currency: 'KWD', sent: 3.075, recorded: 3.074 },
    ]);
  });
});

it.each(['7', '8'])('keeps blind retries out of count warnings for cashier %s', async (id) => {
  store.getState().addReplayNotice(bySara());
  signIn(id);
  render(<Till />);
  await expect(screen.findByText(TITLE, {}, { timeout: 200 })).rejects.toThrow();
  expect(screen.queryByText(/Sara/)).toBeNull();
  expect(store.getState().countNotices).toEqual([]);
  expect(store.getState().replayNotices).toMatchObject([{ replayed: true, userId: '7' }]);
});
