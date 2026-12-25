import path from 'node:path';
import type { ReactNode } from 'react';
import { act, cleanup, renderHook, waitFor } from '@testing-library/react';
import { onlineManager, QueryClient, QueryClientProvider } from '@tanstack/react-query';
import type { SaveGuidePreferencesResponse } from '@voxire/voxie/hub/portal/v1/types';
import { toast } from 'sonner';
import { afterEach, beforeAll, beforeEach, describe, expect, it, vi } from 'vitest';
import { initTestI18nFrom } from '../../test/i18nTestInstance';
import en from '../locales/en/guide.json';
import {
  applyGuideChange,
  guidePreferencesKey,
  normalizeGuide,
  portalGuideClient,
  useGuidePreferences,
  useSaveGuidePreferences,
  type GuidePreferences,
} from './guidePreferences';

const base: GuidePreferences = { enabled: true, dismissed: ['flow.board'], introSeen: false };
const key = [...guidePreferencesKey, 7];

function deferred() {
  let resolve!: (value: SaveGuidePreferencesResponse) => void;
  let reject!: (error: Error) => void;
  const promise = new Promise<SaveGuidePreferencesResponse>((res, rej) => {
    resolve = res;
    reject = rej;
  });
  return { promise, resolve, reject };
}

function createClient() {
  const client = new QueryClient({ defaultOptions: { queries: { retry: false } } });
  const wrapper = ({ children }: { children: ReactNode }) => (
    <QueryClientProvider client={client}>{children}</QueryClientProvider>
  );
  return { client, wrapper };
}

function setup() {
  const { client, wrapper } = createClient();
  const view = renderHook(
    () => ({ guide: useGuidePreferences(7), save: useSaveGuidePreferences(7) }),
    { wrapper }
  );
  return { client, view };
}

beforeAll(() => initTestI18nFrom(path.resolve(import.meta.dirname, '../locales')));
beforeEach(() => {
  vi.spyOn(portalGuideClient, 'getGuidePreferences').mockResolvedValue({ guide: base });
});
afterEach(() => {
  cleanup();
  vi.restoreAllMocks();
});

describe('normalizeGuide', () => {
  it('reads a missing guide, and missing fields, as off, empty and unseen', () => {
    const off = { enabled: false, dismissed: [], introSeen: false };
    expect(normalizeGuide(undefined)).toEqual(off);
    expect(normalizeGuide({})).toEqual(off);
  });

  it('fills in the fields the server leaves out of an enabled guide', () => {
    expect(normalizeGuide({ enabled: true })).toEqual({
      enabled: true,
      dismissed: [],
      introSeen: false,
    });
  });
});

describe('applyGuideChange', () => {
  it('applyGuideChange adds dismissed ids without duplicates', () => {
    const next = applyGuideChange(base, { dismiss: ['crm.deal', 'flow.board', 'crm.deal'] });
    expect(next.dismissed).toEqual(['crm.deal', 'flow.board']);
  });

  it('applyGuideChange clears then dismisses when restoreAll and dismiss arrive together', () => {
    const next = applyGuideChange(base, { restoreAll: true, dismiss: ['crm.deal'] });
    expect(next.dismissed).toEqual(['crm.deal']);
  });

  it('removes restored ids before adding dismissed ones', () => {
    const next = applyGuideChange(base, { restore: ['flow.board'], dismiss: ['flow.board'] });
    expect(next.dismissed).toEqual(['flow.board']);
    expect(applyGuideChange(base, { restore: ['flow.board'] }).dismissed).toEqual([]);
  });

  it('applyGuideChange leaves enabled and introSeen alone when they are not sent', () => {
    const current = { enabled: true, dismissed: [], introSeen: true };
    expect(applyGuideChange(current, { dismiss: ['crm.deal'] })).toMatchObject({
      enabled: true,
      introSeen: true,
    });
    expect(applyGuideChange(current, { enabled: false }).enabled).toBe(false);
  });
});

describe('guide preference hooks', () => {
  it('shows the change at once and keeps the server answer on success', async () => {
    const answer = deferred();
    const post = vi
      .spyOn(portalGuideClient, 'saveGuidePreferences')
      .mockReturnValue(answer.promise);
    const { view } = setup();
    await waitFor(() => expect(view.result.current.guide).toEqual(base));

    act(() => view.result.current.save.mutate({ dismiss: ['crm.deal'] }));
    await waitFor(() =>
      expect(view.result.current.guide?.dismissed).toEqual(['crm.deal', 'flow.board'])
    );
    expect(post).toHaveBeenCalledWith({ dismiss: ['crm.deal'] });

    await act(async () => answer.resolve({ guide: { dismissed: ['hr.leave'] } }));
    await waitFor(() =>
      expect(view.result.current.guide).toEqual({
        enabled: false,
        dismissed: ['hr.leave'],
        introSeen: false,
      })
    );
  });

  it('reverts to the previous value and shows the save-failed toast when the request rejects', async () => {
    const answer = deferred();
    vi.spyOn(portalGuideClient, 'saveGuidePreferences').mockReturnValue(answer.promise);
    const errorToast = vi.spyOn(toast, 'error');
    const { client, view } = setup();
    await waitFor(() => expect(view.result.current.guide).toEqual(base));
    // The refetch after a failure stays open, so only the rollback can restore.
    vi.mocked(portalGuideClient.getGuidePreferences).mockReturnValue(new Promise(() => {}));

    act(() => view.result.current.save.mutate({ enabled: false }));
    await waitFor(() => expect(view.result.current.guide?.enabled).toBe(false));

    await act(async () => answer.reject(new Error('offline')));
    await waitFor(() => expect(errorToast).toHaveBeenCalledWith(en.saveFailed));
    expect(client.getQueryData(key)).toEqual(base);
    expect(portalGuideClient.getGuidePreferences).toHaveBeenCalledTimes(2);
  });

  it('tries a save while offline, so it fails at once instead of waiting', async () => {
    vi.spyOn(portalGuideClient, 'saveGuidePreferences').mockRejectedValue(new Error('offline'));
    const errorToast = vi.spyOn(toast, 'error');
    const { client, view } = setup();
    await waitFor(() => expect(view.result.current.guide).toEqual(base));

    onlineManager.setOnline(false);
    try {
      act(() => view.result.current.save.mutate({ dismiss: ['crm.deal'] }));
      await waitFor(() => expect(errorToast).toHaveBeenCalledWith(en.saveFailed));
      expect(client.getQueryData(key)).toEqual(base);
    } finally {
      onlineManager.setOnline(true);
    }
  });

  it('keeps both of two overlapping dismissals, during and after the saves', async () => {
    const first = deferred();
    const second = deferred();
    const post = vi
      .spyOn(portalGuideClient, 'saveGuidePreferences')
      .mockReturnValueOnce(first.promise)
      .mockReturnValueOnce(second.promise);
    const { client, view } = setup();
    await waitFor(() => expect(view.result.current.guide).toEqual(base));
    const both = ['crm.deal', 'flow.board', 'hr.leave'];

    act(() => view.result.current.save.mutate({ dismiss: ['crm.deal'] }));
    act(() => view.result.current.save.mutate({ dismiss: ['hr.leave'] }));
    await waitFor(() => expect(view.result.current.guide?.dismissed).toEqual(both));

    await act(async () =>
      first.resolve({ guide: { enabled: true, dismissed: ['crm.deal', 'flow.board'] } })
    );
    await waitFor(() => expect(post).toHaveBeenCalledTimes(2));
    expect(client.getQueryData<GuidePreferences>(key)?.dismissed).toEqual(both);

    await act(async () => second.resolve({ guide: { enabled: true, dismissed: both } }));
    await waitFor(() => expect(client.isMutating()).toBe(0));
    expect(client.getQueryData<GuidePreferences>(key)?.dismissed).toEqual(both);
  });

  it.each([
    { name: 'both fail', fails: [true, true], expected: ['flow.board'] },
    { name: 'only the first fails', fails: [true, false], expected: ['flow.board', 'hr.leave'] },
    { name: 'only the second fails', fails: [false, true], expected: ['crm.deal', 'flow.board'] },
  ])('keeps only what was saved when $name', async ({ fails, expected }) => {
    const first = deferred();
    const second = deferred();
    const post = vi
      .spyOn(portalGuideClient, 'saveGuidePreferences')
      .mockReturnValueOnce(first.promise)
      .mockReturnValueOnce(second.promise);
    const errorToast = vi.spyOn(toast, 'error');
    const { client, view } = setup();
    await waitFor(() => expect(view.result.current.guide).toEqual(base));
    // No refetch ever answers, so only the rollback can produce the result.
    vi.mocked(portalGuideClient.getGuidePreferences).mockReturnValue(new Promise(() => {}));
    const shown = () => client.getQueryData<GuidePreferences>(key)?.dismissed;

    act(() => view.result.current.save.mutate({ dismiss: ['crm.deal'] }));
    act(() => view.result.current.save.mutate({ dismiss: ['hr.leave'] }));
    await waitFor(() => expect(shown()).toEqual(['crm.deal', 'flow.board', 'hr.leave']));

    await act(async () => {
      if (fails[0]) first.reject(new Error('offline'));
      else first.resolve({ guide: { enabled: true, dismissed: ['crm.deal', 'flow.board'] } });
    });
    await waitFor(() => expect(post).toHaveBeenCalledTimes(2));
    // The second is still in flight, so its change stays on screen.
    expect(shown()).toContain('hr.leave');
    expect(shown()?.includes('crm.deal')).toBe(!fails[0]);

    await act(async () => {
      if (fails[1]) second.reject(new Error('offline'));
      else second.resolve({ guide: { enabled: true, dismissed: expected } });
    });
    await waitFor(() => expect(client.isMutating()).toBe(0));
    expect(shown()).toEqual(expected);
    expect(errorToast).toHaveBeenCalledTimes(fails.filter(Boolean).length);
  });

  it('keeps an unconfirmed change on screen when the preferences are refetched', async () => {
    const answer = deferred();
    vi.spyOn(portalGuideClient, 'saveGuidePreferences').mockReturnValue(answer.promise);
    const { client, view } = setup();
    await waitFor(() => expect(view.result.current.guide).toEqual(base));
    act(() => view.result.current.save.mutate({ dismiss: ['crm.deal'] }));
    await waitFor(() => expect(view.result.current.guide?.dismissed).toContain('crm.deal'));

    await act(() => client.refetchQueries({ queryKey: key }));

    expect(client.getQueryData<GuidePreferences>(key)?.dismissed).toEqual([
      'crm.deal',
      'flow.board',
    ]);
    await act(async () => answer.resolve({ guide: base }));
  });

  it('ignores a cancelled read that answers after a save', async () => {
    const saved = { enabled: true, dismissed: ['crm.deal', 'flow.board'] };
    vi.spyOn(portalGuideClient, 'saveGuidePreferences')
      .mockResolvedValueOnce({ guide: saved })
      .mockRejectedValueOnce(new Error('offline'));
    const { client, view } = setup();
    await waitFor(() => expect(view.result.current.guide).toEqual(base));
    let answerStaleRead!: () => void;
    vi.mocked(portalGuideClient.getGuidePreferences)
      .mockReturnValueOnce(
        new Promise((resolve) => {
          answerStaleRead = () => resolve({ guide: base });
        })
      )
      .mockReturnValue(new Promise(() => {}));
    act(() => void client.refetchQueries({ queryKey: key }));

    await act(() => view.result.current.save.mutateAsync({ dismiss: ['crm.deal'] }));
    await act(async () => answerStaleRead());
    await act(async () => {
      await expect(view.result.current.save.mutateAsync({ enabled: false })).rejects.toThrow();
    });

    expect(client.getQueryData<GuidePreferences>(key)).toMatchObject(saved);
  });

  it.each([
    { outcome: 'succeeds', fails: false, dismissedForA: ['hr.leave'], toasts: 0 },
    { outcome: 'fails', fails: true, dismissedForA: ['flow.board'], toasts: 1 },
  ])(
    'keeps a pending save with its own person when it $outcome after a user change',
    async ({ fails, dismissedForA, toasts }) => {
      const answer = deferred();
      vi.spyOn(portalGuideClient, 'saveGuidePreferences').mockReturnValue(answer.promise);
      const errorToast = vi.spyOn(toast, 'error');
      const other = { enabled: true, dismissed: ['erp.stock'], introSeen: true };
      vi.mocked(portalGuideClient.getGuidePreferences)
        .mockResolvedValueOnce({ guide: base })
        .mockResolvedValueOnce({ guide: other });
      const { client, wrapper } = createClient();
      const view = renderHook(
        (userId: number) => ({
          guide: useGuidePreferences(userId),
          save: useSaveGuidePreferences(userId),
        }),
        { wrapper, initialProps: 7 }
      );
      await waitFor(() => expect(view.result.current.guide).toEqual(base));
      act(() => view.result.current.save.mutate({ dismiss: ['crm.deal'] }));
      await waitFor(() => expect(view.result.current.guide?.dismissed).toContain('crm.deal'));

      view.rerender(8);
      await waitFor(() => expect(view.result.current.guide).toEqual(other));
      await act(async () => {
        if (fails) answer.reject(new Error('offline'));
        else answer.resolve({ guide: { enabled: true, dismissed: ['hr.leave'] } });
      });
      await waitFor(() => expect(client.isMutating()).toBe(0));

      expect(client.getQueryData([...guidePreferencesKey, 8])).toEqual(other);
      expect(client.getQueryData<GuidePreferences>(key)?.dismissed).toEqual(dismissedForA);
      expect(client.getQueryData(['portal-guide-saves', 7])).toMatchObject({ pending: [] });
      expect(errorToast).toHaveBeenCalledTimes(toasts);
    }
  );
});
