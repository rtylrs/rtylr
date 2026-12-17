import React from 'react';
import { act, cleanup, fireEvent, render, screen, waitFor } from '@testing-library/react';
import { Toaster } from 'sonner';
import { switchLanguage } from '../../test/i18n';
import { afterEach, beforeEach, describe, expect, it } from 'vitest';
import { useSessionCloseQueueStore } from '../../shared/stores/sessionCloseQueueStore';
import { countDifferences } from './closeCounts';
import { useCloseCountNotices } from './useCloseCountNotices';

const Till = (): React.JSX.Element => {
  useCloseCountNotices();
  return <Toaster />;
};

const store = useSessionCloseQueueStore;

beforeEach(() => {
  store.setState({ queue: [], countNotices: [] });
});

afterEach(async () => {
  cleanup();
  await switchLanguage('en');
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
    const text = /The server has .\$90\.00. · LBP not counted\. Your count was .\$150\.00. · .LBP.5,000/;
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
