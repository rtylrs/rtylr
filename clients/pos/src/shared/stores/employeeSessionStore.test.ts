import { describe, it, expect, beforeEach, afterEach, vi } from 'vitest';
import { clearTestBusinessToken, setTestBusinessToken } from '../../test/tokenHelper';
import {
  setActiveLocationScope,
  withPersistenceSuppressed,
} from '../services/storage/posTenantStorage';

const userClient = vi.hoisted(() => ({
  verifyPOSUserPIN: vi.fn(),
}));

vi.mock('@voxire/api', async (importOriginal) => ({
  ...(await importOriginal<typeof import('@voxire/api')>()),
  createOneKitClient: () => userClient,
}));

import { pinSignInRemainingMs, useEmployeeSessionStore } from './employeeSessionStore';
import { useTerminalContextStore } from './terminalContextStore';

const { getState, setState } = useEmployeeSessionStore;

const verifyResponse = (overrides: Record<string, unknown> = {}): Record<string, unknown> => ({
  operator_token: 'signed.employee.token',
  operator_token_expires_at: '2026-12-12T20:00:00Z',
  user_id: 42,
  pos_user_id: 7,
  location_id: 3,
  display_name: 'Alice',
  role: 'manager',
  can_void: true,
  can_refund: true,
  can_open_drawer: true,
  can_apply_discount: true,
  max_discount_pct: 100,
  ...overrides,
});

beforeEach(() => {
  vi.useFakeTimers();
  vi.setSystemTime(new Date('2026-12-12T08:00:00Z'));
  setTestBusinessToken(101);
  setActiveLocationScope(3);
  setState({ employee: null, isActive: false, loading: false, error: null, errorKey: null });
  useTerminalContextStore.setState({ businessId: null, locationId: null, terminalId: null });
  vi.clearAllMocks();
});

afterEach(() => {
  clearTestBusinessToken();
  setActiveLocationScope(null);
  vi.useRealTimers();
});

describe('employeeSessionStore', () => {
  it('starts with no employee and inactive', () => {
    expect(getState().employee).toBeNull();
    expect(getState().isActive).toBe(false);
  });

  it('authenticates a roster operator and stores capabilities', async () => {
    vi.mocked(userClient.verifyPOSUserPIN).mockResolvedValueOnce(verifyResponse());

    await getState().authenticatePin(3, 42, '1234');

    expect(userClient.verifyPOSUserPIN).toHaveBeenCalledWith({
      locationId: '3',
      userId: '42',
      pin: '1234',
    });
    expect(getState().isActive).toBe(true);
    expect(getState().employee).toEqual({
      id: '42',
      posUserId: '7',
      locationId: 3,
      name: 'Alice',
      role: 'manager',
      capabilities: {
        canVoid: true,
        canRefund: true,
        canOpenDrawer: true,
        canApplyDiscount: true,
        maxDiscountPct: 100,
      },
      operatorToken: 'signed.employee.token',
      operatorTokenExpiresAt: '2026-12-12T20:00:00Z',
    });
  });

  it('keeps the PIN employee token the server signed', async () => {
    vi.mocked(userClient.verifyPOSUserPIN).mockResolvedValueOnce(
      verifyResponse({
        operatorToken: 'signed.employee.token',
        operatorTokenExpiresAt: '2026-12-12T20:00:00Z',
      })
    );

    await getState().authenticatePin(3, 42, '1234');

    expect(getState().employee?.operatorToken).toBe('signed.employee.token');
    expect(getState().employee?.operatorTokenExpiresAt).toBe('2026-12-12T20:00:00Z');
  });

  it.each([
    { operator_token: undefined },
    { operator_token: null },
    { operator_token: '   ' },
    { operator_token_expires_at: null },
    { operator_token_expires_at: undefined },
    { operator_token_expires_at: 'tomorrow' },
    { operator_token_expires_at: '2030' },
    { operator_token_expires_at: '2027-02-30T10:00:00Z' },
    { operator_token_expires_at: '2026-12-12T08:00:00Z' },
    { operator_token_expires_at: '2026-12-12T07:59:59Z' },
    { user_id: 13 },
    { user_id: 42.5 },
    { pos_user_id: 0 },
    { location_id: 4 },
  ])('keeps the till locked on an invalid PIN session %j', async (fields) => {
    userClient.verifyPOSUserPIN.mockResolvedValueOnce(verifyResponse(fields));
    await expect(getState().authenticatePin(3, 42, '1234')).rejects.toMatchObject({
      key: 'login.pin.sessionUnavailable',
    });
    expect(getState()).toMatchObject({
      employee: null,
      isActive: false,
      loading: false,
      errorKey: 'login.pin.sessionUnavailable',
    });
  });

  it('names its own register, and never one of another location', async () => {
    useTerminalContextStore.setState({ businessId: '101', locationId: 3, terminalId: 12 });
    userClient.verifyPOSUserPIN.mockResolvedValue(verifyResponse());
    await getState().authenticatePin(3, 42, '1234');
    expect(userClient.verifyPOSUserPIN).toHaveBeenLastCalledWith(
      expect.objectContaining({ locationId: '3', terminalId: '12' })
    );
    await getState().authenticatePin(4, 42, '1234').catch(() => undefined);
    expect(userClient.verifyPOSUserPIN).toHaveBeenLastCalledWith(
      expect.objectContaining({ locationId: '4', terminalId: undefined })
    );
  });

  it('asks for the register again when the server no longer knows it', async () => {
    useTerminalContextStore.setState({ businessId: '101', locationId: 3, terminalId: 12 });
    const gone = Object.assign(new Error('Register not found'), { statusCode: 404 });
    userClient.verifyPOSUserPIN.mockRejectedValueOnce(gone);
    await expect(getState().authenticatePin(3, 42, '1234')).rejects.toBe(gone);
    expect(useTerminalContextStore.getState()).toMatchObject({ locationId: null, terminalId: null });
    expect(getState()).toMatchObject({ isActive: false, error: null });
  });

  it('does not accept a pending sign-in after the business changes', async () => {
    userClient.verifyPOSUserPIN.mockResolvedValueOnce(verifyResponse());
    const pending = getState().authenticatePin(3, 42, '1234');
    setTestBusinessToken(202);
    await expect(pending).rejects.toMatchObject({ key: 'login.pin.sessionUnavailable' });
    expect(getState()).toMatchObject({
      isActive: false,
      employee: null,
      loading: false,
      error: expect.stringMatching(/\S/),
      errorKey: 'login.pin.sessionUnavailable',
    });
    expect(localStorage.getItem('employee-session:202')).toBeNull();
  });

  it.each(['success', 'failure'])(
    'shows a generic refusal after a device account change on PIN %s',
    async (result) => {
      if (result === 'failure') {
        userClient.verifyPOSUserPIN.mockRejectedValueOnce(
          Object.assign(new Error('Previous account details'), { statusCode: 403 })
        );
      } else {
        userClient.verifyPOSUserPIN.mockResolvedValueOnce(verifyResponse());
      }
      const pending = getState().authenticatePin(3, 42, '1234');
      setTestBusinessToken(101, 77);
      localStorage.setItem('employee-session:101', 'new account session');
      await expect(pending).rejects.toMatchObject({ key: 'login.pin.sessionUnavailable' });
      await expect(pending).rejects.not.toThrow('Previous account details');
      expect(getState()).toMatchObject({
        isActive: false,
        employee: null,
        loading: false,
        error: expect.stringMatching(/\S/),
        errorKey: 'login.pin.sessionUnavailable',
      });
      expect(getState().error).not.toContain('Previous account details');
      expect(localStorage.getItem('employee-session:101')).toBe('new account session');
    }
  );

  it('keeps a sign-in in progress when clearing an old error', async () => {
    userClient.verifyPOSUserPIN.mockResolvedValueOnce(verifyResponse());
    const pending = getState().authenticatePin(3, 42, '1234');
    getState().clearError();
    await pending;
    expect(getState()).toMatchObject({ isActive: true, employee: { id: '42' }, loading: false });
  });

  it('never reactivates a sign-in cancelled by sign-out', async () => {
    userClient.verifyPOSUserPIN.mockResolvedValueOnce(verifyResponse());
    const pending = getState().authenticatePin(3, 42, '1234');
    getState().endSession();
    await expect(pending).rejects.toThrow();
    expect(getState()).toMatchObject({ isActive: false, employee: null, loading: false });
  });

  it.each(['success', 'failure'])(
    'does not replace another business’s session on a late PIN %s',
    async (result) => {
      let finish = () => {};
      userClient.verifyPOSUserPIN.mockReturnValueOnce(
        new Promise((resolve, reject) => {
          finish = () =>
            result === 'success'
              ? resolve(verifyResponse())
              : reject(new Error('Previous account details'));
        })
      );
      const pending = getState().authenticatePin(3, 42, '1234');
      setTestBusinessToken(202);
      userClient.verifyPOSUserPIN.mockResolvedValueOnce(verifyResponse({ user_id: 11 }));
      await getState().authenticatePin(3, 11, '1234');
      const saved = localStorage.getItem('employee-session:202');
      finish();
      await expect(pending).rejects.toMatchObject({ key: 'login.pin.sessionUnavailable' });
      expect(getState()).toMatchObject({
        isActive: true,
        employee: { id: '11' },
        error: null,
        errorKey: null,
      });
      expect(localStorage.getItem('employee-session:202')).toBe(saved);
    }
  );

  it('restores a valid offline session only for its business and location', async () => {
    userClient.verifyPOSUserPIN.mockResolvedValueOnce(verifyResponse());
    await getState().authenticatePin(3, 42, '1234');
    const employee = getState().employee;

    setTestBusinessToken(202);
    await useEmployeeSessionStore.persist.rehydrate();
    expect(getState()).toMatchObject({ employee: null, isActive: false });

    setTestBusinessToken(101);
    await useEmployeeSessionStore.persist.rehydrate();
    expect(getState()).toMatchObject({ employee, isActive: true });
    expect(userClient.verifyPOSUserPIN).toHaveBeenCalledTimes(1);

    setActiveLocationScope(4);
    await useEmployeeSessionStore.persist.rehydrate();
    expect(getState()).toMatchObject({ employee: null, isActive: false });
  });

  it.each([
    { operatorToken: null },
    { operatorToken: '   ' },
    { operatorTokenExpiresAt: undefined },
    { operatorTokenExpiresAt: 'invalid' },
    { operatorTokenExpiresAt: '2026-12-12T08:00:00Z' },
  ])('never activates a stale session during hydration %j', async (fields) => {
    userClient.verifyPOSUserPIN.mockResolvedValueOnce(verifyResponse());
    await getState().authenticatePin(3, 42, '1234');
    const employee = { ...getState().employee, ...fields };
    localStorage.setItem(
      'employee-session:101',
      JSON.stringify({
        state: { employee, isActive: true },
        version: 0,
      })
    );
    withPersistenceSuppressed(() => getState().endSession());
    const activated = vi.fn();
    const unsubscribe = useEmployeeSessionStore.subscribe((s) => {
      if (s.isActive) activated();
    });
    await useEmployeeSessionStore.persist.rehydrate();
    unsubscribe();
    expect(activated).not.toHaveBeenCalled();
    expect(getState()).toMatchObject({ employee: null, isActive: false });
  });

  it('drops the token when the employee signs out', async () => {
    vi.mocked(userClient.verifyPOSUserPIN).mockResolvedValueOnce(
      verifyResponse({ operatorToken: 'signed.employee.token' })
    );
    await getState().authenticatePin(3, 42, '1234');

    getState().endSession();

    expect(getState().employee).toBeNull();
  });
});

describe('pinSignInRemainingMs', () => {
  const now = Date.parse('2026-12-12T08:00:00Z');
  const employee = (operatorTokenExpiresAt?: string | null) => ({
    id: '42',
    posUserId: '7',
    locationId: 3,
    name: 'Alice',
    role: 'cashier',
    capabilities: {
      canVoid: false,
      canRefund: false,
      canOpenDrawer: false,
      canApplyDiscount: false,
      maxDiscountPct: 0,
    },
    operatorToken: 'signed.employee.token',
    operatorTokenExpiresAt,
  });

  it('counts down to the expiry the server gave', () => {
    expect(pinSignInRemainingMs(employee('2026-12-12T20:00:00Z'), now)).toBe(12 * 60 * 60 * 1000);
  });

  it('is zero once expired, or when the expiry cannot be read', () => {
    expect(pinSignInRemainingMs(employee('2026-12-12T07:00:00Z'), now)).toBe(0);
    expect(pinSignInRemainingMs(employee('not a date'), now)).toBe(0);
  });

  it('expires incomplete sessions and leaves a signed-out till idle', () => {
    expect(pinSignInRemainingMs(employee(null), now)).toBe(0);
    expect(pinSignInRemainingMs(employee(undefined), now)).toBe(0);
    expect(pinSignInRemainingMs(null, now)).toBeNull();
  });

  it('defaults missing capability flags to false/0', async () => {
    vi.mocked(userClient.verifyPOSUserPIN).mockResolvedValueOnce(
      verifyResponse({
        role: 'cashier',
        can_void: undefined,
        can_refund: undefined,
        can_open_drawer: undefined,
        can_apply_discount: undefined,
        max_discount_pct: undefined,
      })
    );

    await getState().authenticatePin(3, 42, '1234');

    expect(getState().employee?.capabilities).toEqual({
      canVoid: false,
      canRefund: false,
      canOpenDrawer: false,
      canApplyDiscount: false,
      maxDiscountPct: 0,
    });
  });

  it('sets loading true during authentication', async () => {
    let loadingDuringCall = false;
    vi.mocked(userClient.verifyPOSUserPIN).mockImplementation(() => {
      loadingDuringCall = getState().loading;
      return Promise.resolve(verifyResponse());
    });

    await getState().authenticatePin(3, 42, '1234');
    expect(loadingDuringCall).toBe(true);
  });

  it('sets a generic error on failed authentication (no cause leak)', async () => {
    vi.mocked(userClient.verifyPOSUserPIN).mockRejectedValueOnce(
      new Error('401 Invalid credentials')
    );

    await expect(getState().authenticatePin(3, 42, '0000')).rejects.toBeTruthy();
    expect(getState().error).toBe('Incorrect PIN');
    expect(getState().isActive).toBe(false);
    expect(getState().employee).toBeNull();
  });

  it('says the device has no access here instead of calling the PIN wrong', async () => {
    vi.mocked(userClient.verifyPOSUserPIN).mockRejectedValueOnce(
      Object.assign(new Error('refused'), { statusCode: 403 })
    );

    await expect(getState().authenticatePin(3, 42, '123456')).rejects.toMatchObject({
      key: 'login.pin.deviceNoAccess',
    });
    expect(getState().error).not.toBe('Incorrect PIN');
    expect(getState().errorKey).toBe('login.pin.deviceNoAccess');
    expect(getState().isActive).toBe(false);

    vi.mocked(userClient.verifyPOSUserPIN).mockRejectedValueOnce(
      Object.assign(new Error('refused'), { statusCode: 401 })
    );
    await expect(getState().authenticatePin(3, 42, '000000')).rejects.toBeTruthy();
    expect(getState().error).toBe('Incorrect PIN');
    expect(getState().errorKey).toBeNull();
  });

  it('says the employee is not assigned here instead of blaming the device', async () => {
    vi.mocked(userClient.verifyPOSUserPIN).mockRejectedValueOnce(
      Object.assign(new Error('Not assigned to this location'), {
        statusCode: 403,
        code: 'POS_NOT_ASSIGNED_TO_LOCATION',
      })
    );

    await expect(getState().authenticatePin(3, 42, '123456')).rejects.toMatchObject({
      key: 'login.pin.notAssigned',
    });
    expect(getState().errorKey).toBe('login.pin.notAssigned');
    expect(getState().isActive).toBe(false);
    expect(getState().employee).toBeNull();
  });

  it('rejects a blank PIN without calling the API', async () => {
    await expect(getState().authenticatePin(3, 42, '   ')).rejects.toThrow(
      'Enter your employee PIN'
    );
    expect(userClient.verifyPOSUserPIN).not.toHaveBeenCalled();
    expect(getState().isActive).toBe(false);
  });

  it('rejects a malformed verify response without activating a session', async () => {
    vi.mocked(userClient.verifyPOSUserPIN).mockResolvedValueOnce(verifyResponse({ user_id: 0 }));

    await expect(getState().authenticatePin(3, 42, '1234')).rejects.toThrow(
      'Employee login returned invalid employee data'
    );
    expect(getState().isActive).toBe(false);
    expect(getState().employee).toBeNull();
  });

  it('ends the session and clears the employee', () => {
    setState({ isActive: true, error: 'x' });
    getState().endSession();
    expect(getState().employee).toBeNull();
    expect(getState().isActive).toBe(false);
    expect(getState().error).toBeNull();
  });

  it('clears the error', () => {
    setState({ error: 'boom' });
    getState().clearError();
    expect(getState().error).toBeNull();
  });
});
