import { afterEach, describe, expect, test, vi } from 'vitest';
import { render, screen, cleanup, act } from '@testing-library/react';
import React from 'react';
import {
  AppFlagGuard,
  clearServerFlags,
  hydrateServerFlags,
  refreshServerFlags,
  resetServerFlagsForTest,
  resolveFlag,
  setServerFlagSource,
} from './appGuards';
import { FLAG_KEYS, FLAG_PROD_DEFAULTS } from './flags';

/**
 * AppFlagGuard tests. PostHog says no to every flag here: it has no say,
 * so all paths still end at the env-override / prod-default chain.
 *
 * Note: env mutation between tests is unreliable in Vitest because
 * appGuards reads `import.meta.env` at module load. The tests below
 * exercise the prod-default branch only, which is stable. Env-
 * override behaviour is covered by the integration tests in each
 * app's own typecheck (the flag values surface in the UI).
 */

vi.mock('@voxire/observability', () => ({
  posthog: {
    isFeatureEnabled: () => false,
    onFeatureFlags: () => () => undefined,
  },
}));

afterEach(() => {
  cleanup();
  resetServerFlagsForTest();
});

describe('AppFlagGuard', () => {
  test('renders children when prod default for the flag is true', () => {
    // Find a flag whose prod default is `true`. Recruit is on by
    // default per the plan-locked rollout.
    const enabledFlag = (
      Object.keys(FLAG_PROD_DEFAULTS) as Array<keyof typeof FLAG_PROD_DEFAULTS>
    ).find((k) => FLAG_PROD_DEFAULTS[k] === true);
    expect(enabledFlag).toBeDefined();

    render(
      <AppFlagGuard flag={enabledFlag!} fallback={<span>blocked</span>}>
        <span>protected</span>
      </AppFlagGuard>
    );
    expect(screen.queryByText('protected')).not.toBeNull();
    expect(screen.queryByText('blocked')).toBeNull();
  });

  test('renders fallback when prod default for the flag is false', () => {
    // Find a flag whose prod default is `false` - most app flags are
    // off until launch gate flips them.
    const disabledFlag = (
      Object.keys(FLAG_PROD_DEFAULTS) as Array<keyof typeof FLAG_PROD_DEFAULTS>
    ).find((k) => FLAG_PROD_DEFAULTS[k] === false);
    expect(disabledFlag).toBeDefined();

    render(
      <AppFlagGuard flag={disabledFlag!} fallback={<span>blocked</span>}>
        <span>protected</span>
      </AppFlagGuard>
    );
    expect(screen.queryByText('blocked')).not.toBeNull();
    expect(screen.queryByText('protected')).toBeNull();
  });

  test('FLAG_KEYS surface stable string values', () => {
    expect(FLAG_KEYS.APP_RECRUIT).toBe('app.recruit');
    expect(FLAG_KEYS.APP_ERP).toBe('app.erp');
  });

  test('Super-Admin server flag hydration overrides prod default live', async () => {
    render(
      <AppFlagGuard flag={FLAG_KEYS.APP_MENU_ORDERING} fallback={<span>disabled-by-admin</span>}>
        <span>ordering-active</span>
      </AppFlagGuard>
    );
    expect(screen.queryByText('ordering-active')).not.toBeNull();

    const mockFetch = vi.fn().mockResolvedValue({
      ok: true,
      json: async () => ({
        features: {
          [FLAG_KEYS.APP_MENU_ORDERING]: { key: FLAG_KEYS.APP_MENU_ORDERING, enabled: false },
        },
      }),
    }) as unknown as typeof fetch;

    await act(async () => {
      await hydrateServerFlags(mockFetch);
    });

    expect(screen.queryByText('disabled-by-admin')).not.toBeNull();
    expect(screen.queryByText('ordering-active')).toBeNull();
  });

  test('server flag hydration fails open on network errors', async () => {
    const failingFetch = vi.fn().mockRejectedValue(new Error('offline')) as unknown as typeof fetch;

    await act(async () => {
      await hydrateServerFlags(failingFetch);
    });

    render(
      <AppFlagGuard flag={FLAG_KEYS.APP_MENU_ORDERING} fallback={<span>disabled-by-admin</span>}>
        <span>ordering-active</span>
      </AppFlagGuard>
    );
    expect(screen.queryByText('ordering-active')).not.toBeNull();
  });

  describe('flags of the signed-in user', () => {
    const useSignedInSource = (fetch: typeof globalThis.fetch) =>
      setServerFlagSource({ fetch, signedIn: () => true, owner: () => '7:303' });
    const flagsBody = (enabled: boolean) => ({
      ok: true,
      json: async () => ({ features: { [FLAG_KEYS.APP_FLOW_RELEASES]: { enabled } } }),
    });

    test('reads the user\'s own flags, so a flag on for their business applies', async () => {
      const mine = vi.fn().mockResolvedValue(flagsBody(true)) as unknown as typeof fetch;
      const publicFetch = vi.fn().mockResolvedValue(flagsBody(false)) as unknown as typeof fetch;
      useSignedInSource(mine);

      await hydrateServerFlags(publicFetch);

      expect(resolveFlag(FLAG_KEYS.APP_FLOW_RELEASES)).toBe(true);
      expect(vi.mocked(mine).mock.calls[0][0]).toMatch(/\/hub\/feature\/v1\/features\/me$/);
      expect(publicFetch).not.toHaveBeenCalled();
    });

    test('falls back to the public flags when the user\'s read is refused', async () => {
      const mine = vi.fn().mockResolvedValue({ ok: false, json: async () => ({}) }) as unknown as typeof fetch;
      const publicFetch = vi.fn().mockResolvedValue(flagsBody(false)) as unknown as typeof fetch;
      useSignedInSource(mine);

      await hydrateServerFlags(publicFetch);

      expect(vi.mocked(publicFetch).mock.calls[0][0]).toMatch(/\/hub\/feature\/v1\/features$/);
      expect(resolveFlag(FLAG_KEYS.APP_FLOW_RELEASES)).toBe(false);
    });

    test('public flags cannot enable targeted Flow gates after a failed user read', async () => {
      const mine = vi.fn().mockRejectedValue(new Error('offline')) as unknown as typeof fetch;
      const targeted = [
        FLAG_KEYS.APP_FLOW_LABEL_CREATE,
        FLAG_KEYS.APP_FLOW_PREVIEWS,
        FLAG_KEYS.APP_FLOW_RELEASES,
        FLAG_KEYS.APP_FLOW_CHANGELOG,
      ];
      const publicFetch = vi.fn().mockResolvedValue({
        ok: true,
        json: async () => ({
          features: Object.fromEntries(targeted.map((key) => [key, { enabled: true }])),
        }),
      });
      useSignedInSource(mine);

      await hydrateServerFlags(publicFetch);

      for (const key of targeted) expect(resolveFlag(key)).toBe(false);
    });

    test('a targeted release appears and closes again if both refresh reads fail', async () => {
      const mine = vi.fn().mockResolvedValueOnce(flagsBody(true)).mockRejectedValue(new Error('offline'));
      const publicFetch = vi.fn().mockRejectedValue(new Error('offline'));
      useSignedInSource(mine);
      render(
        <AppFlagGuard flag={FLAG_KEYS.APP_FLOW_RELEASES} fallback={<span>hidden</span>}>
          <span>Releases</span>
        </AppFlagGuard>
      );
      expect(screen.getByText('hidden')).toBeTruthy();
      await act(() => hydrateServerFlags(publicFetch));
      expect(screen.getByText('Releases')).toBeTruthy();
      await act(async () => {
        refreshServerFlags();
        await hydrateServerFlags(publicFetch);
      });
      expect(screen.getByText('hidden')).toBeTruthy();
    });

    describe('when a refresh cannot read any flags', () => {
      const targeted = [
        FLAG_KEYS.APP_FLOW_LABEL_CREATE,
        FLAG_KEYS.APP_FLOW_PREVIEWS,
        FLAG_KEYS.APP_FLOW_RELEASES,
        FLAG_KEYS.APP_FLOW_CHANGELOG,
      ];
      const readThenFail = async (ownerAfter: string | null): Promise<void> => {
        let owner: string | null = '7:303';
        const mine = vi
          .fn()
          .mockResolvedValueOnce({
            ok: true,
            json: async () => ({
              features: {
                [FLAG_KEYS.APP_POS_REGISTER]: { enabled: true },
                [FLAG_KEYS.APP_MENU_ORDERING]: { enabled: false },
                ...Object.fromEntries(targeted.map((key) => [key, { enabled: true }])),
              },
            }),
          })
          .mockRejectedValue(new Error('offline'));
        const publicFetch = vi.fn().mockRejectedValue(new Error('offline'));
        setServerFlagSource({ fetch: mine, signedIn: () => true, owner: () => owner });
        await hydrateServerFlags(publicFetch);
        expect(resolveFlag(FLAG_KEYS.APP_POS_REGISTER)).toBe(true);
        for (const key of targeted) expect(resolveFlag(key)).toBe(true);

        owner = ownerAfter;
        refreshServerFlags();
        await hydrateServerFlags(publicFetch);
        expect(publicFetch).toHaveBeenCalledTimes(ownerAfter === null ? 0 : 1);
        for (const key of targeted) expect(resolveFlag(key)).toBe(false);
      };

      test('the same session keeps its last known flags, except the targeted Flow gates', async () => {
        await readThenFail('7:303');

        expect(resolveFlag(FLAG_KEYS.APP_POS_REGISTER)).toBe(true);
        expect(resolveFlag(FLAG_KEYS.APP_MENU_ORDERING)).toBe(false);
      });

      test.each([
        ['another person', '8:303'],
        ['another business', '7:404'],
        ['an unknown session', null],
      ])('%s never keeps the flags read before', async (_who, ownerAfter) => {
        await readThenFail(ownerAfter);

        expect(resolveFlag(FLAG_KEYS.APP_POS_REGISTER)).toBe(false);
        expect(resolveFlag(FLAG_KEYS.APP_MENU_ORDERING)).toBe(true);
      });
    });

    test('logout clears grants immediately even if the public read fails', async () => {
      let signedIn = true;
      const mine = vi.fn().mockResolvedValue(flagsBody(true));
      const publicFetch = vi.fn().mockRejectedValue(new Error('offline'));
      setServerFlagSource({ fetch: mine, signedIn: () => signedIn, owner: () => '7:303' });
      await hydrateServerFlags(publicFetch);
      expect(resolveFlag(FLAG_KEYS.APP_FLOW_RELEASES)).toBe(true);
      signedIn = false;
      refreshServerFlags();
      expect(resolveFlag(FLAG_KEYS.APP_FLOW_RELEASES)).toBe(false);
      await hydrateServerFlags(publicFetch);
      expect(publicFetch).toHaveBeenCalledTimes(1);
      expect(resolveFlag(FLAG_KEYS.APP_FLOW_RELEASES)).toBe(false);
    });

    test('a late authenticated response cannot restore flags after sign-out', async () => {
      let finish!: (value: ReturnType<typeof flagsBody>) => void;
      const mine = vi.fn(() => new Promise<ReturnType<typeof flagsBody>>((resolve) => {
        finish = resolve;
      }));
      useSignedInSource(mine as unknown as typeof fetch);
      const pending = hydrateServerFlags(vi.fn());
      clearServerFlags();
      finish(flagsBody(true));
      await pending;
      expect(resolveFlag(FLAG_KEYS.APP_FLOW_RELEASES)).toBe(false);
    });

    test('reads only the public flags when no one is signed in', async () => {
      const mine = vi.fn() as unknown as typeof fetch;
      const publicFetch = vi.fn().mockResolvedValue(flagsBody(false)) as unknown as typeof fetch;
      setServerFlagSource({ fetch: mine, signedIn: () => false });

      await hydrateServerFlags(publicFetch);

      expect(mine).not.toHaveBeenCalled();
      expect(publicFetch).toHaveBeenCalledTimes(1);
    });

    test('a source registered after the public read is used by the next read', async () => {
      const publicFetch = vi.fn().mockResolvedValue(flagsBody(false)) as unknown as typeof fetch;
      await hydrateServerFlags(publicFetch);
      expect(resolveFlag(FLAG_KEYS.APP_FLOW_RELEASES)).toBe(false);

      const mine = vi.fn().mockResolvedValue(flagsBody(true)) as unknown as typeof fetch;
      useSignedInSource(mine);
      await hydrateServerFlags(publicFetch);

      expect(resolveFlag(FLAG_KEYS.APP_FLOW_RELEASES)).toBe(true);
    });

    test('a slow public read that lands last never replaces the user\'s flags', async () => {
      let landPublic: (value: unknown) => void = () => undefined;
      const publicFetch = vi.fn(
        () => new Promise((resolve) => (landPublic = resolve))
      ) as unknown as typeof fetch;
      const firstRead = hydrateServerFlags(publicFetch);

      const mine = vi.fn().mockResolvedValue(flagsBody(true)) as unknown as typeof fetch;
      useSignedInSource(mine);
      await hydrateServerFlags(publicFetch);
      expect(resolveFlag(FLAG_KEYS.APP_FLOW_RELEASES)).toBe(true);

      landPublic(flagsBody(false));
      await firstRead;

      expect(resolveFlag(FLAG_KEYS.APP_FLOW_RELEASES)).toBe(true);
    });

    test('a refresh reads the flags again by itself, as the signed-in user', async () => {
      const mine = vi
        .fn()
        .mockResolvedValueOnce({ ok: false, json: async () => ({}) })
        .mockResolvedValueOnce(flagsBody(true)) as unknown as typeof fetch;
      const publicFetch = vi.fn().mockResolvedValue(flagsBody(false)) as unknown as typeof fetch;
      useSignedInSource(mine);
      await hydrateServerFlags(publicFetch);
      expect(resolveFlag(FLAG_KEYS.APP_FLOW_RELEASES)).toBe(false);

      refreshServerFlags();

      await vi.waitFor(() => expect(resolveFlag(FLAG_KEYS.APP_FLOW_RELEASES)).toBe(true));
      expect(mine).toHaveBeenCalledTimes(2);
    });

    test('a refresh still refused falls back through the fetch the first read was given', async () => {
      const mine = vi.fn().mockResolvedValue({ ok: false, json: async () => ({}) }) as unknown as typeof fetch;
      const publicFetch = vi
        .fn()
        .mockResolvedValueOnce(flagsBody(false))
        .mockResolvedValueOnce({
          ok: true,
          json: async () => ({ features: { [FLAG_KEYS.APP_MENU_ORDERING]: { enabled: true } } }),
        }) as unknown as typeof fetch;
      const globalFetch = vi.spyOn(globalThis, 'fetch');
      useSignedInSource(mine);
      await hydrateServerFlags(publicFetch);
      expect(resolveFlag(FLAG_KEYS.APP_FLOW_RELEASES)).toBe(false);

      refreshServerFlags();

      await vi.waitFor(() => expect(publicFetch).toHaveBeenCalledTimes(2));
      await hydrateServerFlags(publicFetch);
      expect(resolveFlag(FLAG_KEYS.APP_MENU_ORDERING)).toBe(true);
      expect(resolveFlag(FLAG_KEYS.APP_FLOW_RELEASES)).toBe(false);
      expect(globalFetch).not.toHaveBeenCalled();
      globalFetch.mockRestore();
    });
  });
});
