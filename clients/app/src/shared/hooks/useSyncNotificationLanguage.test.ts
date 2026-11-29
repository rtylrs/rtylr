// @vitest-environment happy-dom
import { renderHook, waitFor } from '@testing-library/react';
import { beforeEach, describe, expect, it, vi } from 'vitest';

const updateNotificationProfile = vi.hoisted(() => vi.fn());
vi.mock('../lib/clients', () => ({ notificationClient: { updateNotificationProfile } }));

import { useSyncNotificationLanguage } from './useSyncNotificationLanguage';

beforeEach(() => {
  vi.clearAllMocks();
  window.localStorage.clear();
  updateNotificationProfile.mockResolvedValue({});
});

describe('useSyncNotificationLanguage', () => {
  it('tells the server the language once, and again only when it changes', async () => {
    const { rerender } = renderHook(({ lang }) => useSyncNotificationLanguage('7', lang), {
      initialProps: { lang: 'ar' },
    });
    await waitFor(() => expect(updateNotificationProfile).toHaveBeenCalledWith({ language: 'ar' }));

    rerender({ lang: 'ar' });
    renderHook(() => useSyncNotificationLanguage('7', 'ar'));
    expect(updateNotificationProfile).toHaveBeenCalledTimes(1);

    rerender({ lang: 'fr-FR' });
    await waitFor(() =>
      expect(updateNotificationProfile).toHaveBeenLastCalledWith({ language: 'fr' })
    );
  });

  it('sends nothing when signed out or for a language emails are not written in', () => {
    renderHook(() => useSyncNotificationLanguage(undefined, 'ar'));
    renderHook(() => useSyncNotificationLanguage('7', 'de'));
    expect(updateNotificationProfile).not.toHaveBeenCalled();
  });

  it('tries again later when saving failed', async () => {
    updateNotificationProfile.mockRejectedValueOnce(new Error('offline'));
    renderHook(() => useSyncNotificationLanguage('7', 'ar'));
    await waitFor(() => expect(updateNotificationProfile).toHaveBeenCalledTimes(1));
    renderHook(() => useSyncNotificationLanguage('7', 'ar'));
    await waitFor(() => expect(updateNotificationProfile).toHaveBeenCalledTimes(2));
  });
});
