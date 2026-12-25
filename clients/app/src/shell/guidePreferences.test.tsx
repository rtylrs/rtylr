import path from 'node:path';
import type { ReactNode } from 'react';
import { act, cleanup, renderHook, waitFor } from '@testing-library/react';
import { QueryClient, QueryClientProvider } from '@tanstack/react-query';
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

function setup() {
  const client = new QueryClient({ defaultOptions: { queries: { retry: false } } });
  const wrapper = ({ children }: { children: ReactNode }) => (
    <QueryClientProvider client={client}>{children}</QueryClientProvider>
  );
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
});
