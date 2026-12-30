import { beforeEach, describe, expect, it, vi } from 'vitest';

import { signInForClose } from '../close-session/closeTestIdentity';
import { useRegisterSessionStore } from '../../shared/stores/registerSessionStore';
import { useCashDrawerStore } from '../../shared/stores/cashDrawerStore';

const current = vi.hoisted(() => vi.fn());
vi.mock('@voxire/api', async (original) => ({
  ...(await original<typeof import('@voxire/api')>()),
  createOneKitClient: () => ({ getCurrentSession: current }),
}));

import i18n, { switchLanguage } from '../../test/i18n';
import {
  OpenRegisterInputError,
  openRegisterErrorKey,
  openRegisterSession,
  parseOpeningFloat,
} from './openSessionWorkflow';

describe('openRegisterSession', () => {
  beforeEach(() => {
    signInForClose(42, '8', 7);
    useRegisterSessionStore.getState().setStatus('none');
    useCashDrawerStore.getState().closeDrawer();
    current.mockReset();
  });

  it.each([['150.50', 150.5], [' ', 0]] as const)('binds acknowledged float %s to the authenticated account', async (floatInput, amount) => {
    const openSession = vi.fn(async () => ({ sessionId: '42' }));
    await openRegisterSession({ floatInput, openSession });
    expect(openSession).toHaveBeenCalledWith({ locationId: '4', staffId: '7', openingFloat: amount });
    expect(useCashDrawerStore.getState()).toMatchObject({ openingFloat: amount, sessionId: 42 });
  });

  it('rejects invalid float locally', async () => {
    const openSession = vi.fn();
    await expect(openRegisterSession({ floatInput: '-1', openSession })).rejects.toThrow('Enter a valid opening float.');
    expect(openSession).not.toHaveBeenCalled();
  });

  it.each([403, 401, 422])('never recovers from refusal %s', async (statusCode) => {
    const rejection = Object.assign(new Error('refused'), { statusCode });
    const openSession = vi.fn().mockRejectedValue(rejection);
    await expect(openRegisterSession({ floatInput: '50', openSession })).rejects.toBe(rejection);
    expect(current).not.toHaveBeenCalled();
  });

  it.each([{}, { sessionId: '0' }])('requires matching evidence after an uncertain open %j', async (response) => {
    current.mockResolvedValue({ hasOpenSession: true, session: { id: '42', locationId: '5' } });
    const openSession = vi.fn().mockResolvedValue(response);
    await expect(openRegisterSession({ floatInput: '50', openSession })).rejects.toThrow();
    expect(useRegisterSessionStore.getState().activeSession).toBeNull();
  });

  it.each([new TypeError('Failed to fetch'), Object.assign(new Error('conflict'), { statusCode: 409 })])(
    'recovers without inventing a float from the attempted open', async (error) => {
      current.mockResolvedValue({ hasOpenSession: true, session: { id: '42', locationId: '4' } });
      const openSession = vi.fn().mockRejectedValue(error);
      await openRegisterSession({ floatInput: '50', openSession });
      expect(useCashDrawerStore.getState()).toMatchObject({ sessionId: 42, openingFloat: null });
    }
  );

  it('learns from the server when a drawer it finds open was opened', async () => {
    const openedAt = '2026-12-11T12:09:05Z';
    current.mockResolvedValue({
      hasOpenSession: true,
      session: { id: '42', locationId: '4', openedAt },
    });
    const openSession = vi.fn().mockRejectedValue(new TypeError('Failed to fetch'));
    await openRegisterSession({ floatInput: '50', openSession });
    expect(useRegisterSessionStore.getState().activeSession).toMatchObject({ id: 42, openedAt });
  });

  it('ignores an acknowledgment after another drawer was selected', async () => {
    const openSession = vi.fn(async () => {
      useRegisterSessionStore.getState().setActiveSession({ id: 19, openingFloat: 11 });
      return { sessionId: '42' };
    });
    await expect(openRegisterSession({ floatInput: '50', openSession })).rejects.toThrow();
    expect(useRegisterSessionStore.getState().activeSession).toEqual({ id: 19, openingFloat: 11 });
  });
});

describe('parseOpeningFloat', () => {
  it('rejects text that is not an amount', () => {
    expect(() => parseOpeningFloat('abc')).toThrow('Enter a valid opening float.');
  });
});

describe('openRegisterErrorKey', () => {
  it('tells a cashier without permission to ask a manager', () => {
    expect(i18n.t(openRegisterErrorKey({ statusCode: 403 }))).toBe(
      'You do not have permission to open a register. Ask a manager.'
    );
  });

  it('points at the connection for transport failures', () => {
    expect(i18n.t(openRegisterErrorKey(new TypeError('Failed to fetch')))).toBe(
      'Could not open the register. Check your connection and try again.'
    );
  });

  it('shows an input mistake in the cashier\'s language', async () => {
    let error: unknown;
    try {
      parseOpeningFloat('abc');
    } catch (caught) {
      error = caught;
    }
    expect(error).toBeInstanceOf(OpenRegisterInputError);
    await switchLanguage('ar');
    expect(i18n.t(openRegisterErrorKey(error))).toBe('أدخل رصيدًا افتتاحيًا صالحًا.');
  });
});
