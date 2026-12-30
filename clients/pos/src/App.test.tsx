import { act, cleanup, fireEvent, render, screen, waitFor } from '@testing-library/react';
import { QueryClient, QueryClientProvider } from '@tanstack/react-query';
import { MemoryRouter } from 'react-router-dom';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { clearTestBusinessToken, makeTestJwt, setTestBusinessToken } from './test/tokenHelper';

const { pinSignOut, pinRegister } = vi.hoisted(() => ({ pinSignOut: vi.fn(), pinRegister: vi.fn() }));

vi.mock('@voxire/api', async (importOriginal) => ({
  ...(await importOriginal<typeof import('@voxire/api')>()),
  createOneKitClient: () => ({ pinSignOut, pinRegister }),
}));
vi.mock('./shared/services/settings/loadPOSSettings', () => ({ loadPOSSettings: async () => undefined }));
vi.mock('./shared/services/auth/sessionRestore', () => ({ restoreUserSessionFromCookie: vi.fn() }));
vi.mock('./shared/services/desktop/autoUpdater', () => ({ runDesktopAutoUpdater: vi.fn() }));
vi.mock('./features/open-session/RegisterSessionGate', () => ({ default: () => <p>Selling</p> }));
vi.mock('./features/login', () => ({ default: () => <p>PIN screen</p> }));
vi.mock('./features/login/LocationSelect', () => ({
  default: ({ onComplete }: { onComplete: (location: number, terminal: number) => void }) => (
    <>
      <button onClick={() => onComplete(3, 13)}>Use the other register</button>
      <button onClick={() => onComplete(3, 15)}>Use a third register</button>
      <button onClick={() => onComplete(4, 14)}>Use a register elsewhere</button>
    </>
  ),
}));

import App from './App';
import { useEmployeeSessionStore, type Employee } from './shared/stores/employeeSessionStore';
import { useOfflineQueueStore } from './shared/stores/offlineQueueStore';
import { useTerminalContextStore } from './shared/stores/terminalContextStore';

const claims = { bid: 101, did: 1, uid: 42, exp: Math.floor(Date.now() / 1000) + 3600 };
const token = makeTestJwt({ ...claims, tid: 12 });
const movedToken = makeTestJwt({ ...claims, tid: 13 });

/** Maya is signed in at register 12. */
async function openTill(): Promise<void> {
  const employee: Employee = {
    id: '42',
    posUserId: '7',
    locationId: 3,
    name: 'Maya',
    role: 'cashier',
    capabilities: {
      canVoid: false,
      canRefund: false,
      canOpenDrawer: false,
      canApplyDiscount: false,
      maxDiscountPct: 0,
    },
    operatorToken: token,
    operatorTokenExpiresAt: new Date(Date.now() + 3600_000).toISOString(),
  };
  useEmployeeSessionStore.setState({ employee, isActive: true });
  useTerminalContextStore.setState({ businessId: '101', locationId: 3, terminalId: 12 });
  render(
    <QueryClientProvider client={new QueryClient()}>
      <MemoryRouter>
        <App />
      </MemoryRouter>
    </QueryClientProvider>
  );
  await screen.findByText('Selling');
  expect(pinSignOut).not.toHaveBeenCalled();
}

const sentTokens = (): unknown[] => pinSignOut.mock.calls.map(([row]) => row.operatorToken);

describe('App PIN sign-ins', () => {
  beforeEach(() => {
    localStorage.clear();
    setTestBusinessToken(101);
    pinSignOut.mockReset().mockResolvedValue({ success: true });
    pinRegister.mockReset().mockResolvedValue({ operatorToken: movedToken });
    useOfflineQueueStore.setState({ online: true });
  });

  afterEach(() => {
    cleanup();
    clearTestBusinessToken();
  });

  it('tells the server at once, though the PIN screen has replaced the till', async () => {
    await openTill();
    act(() => useEmployeeSessionStore.getState().endSession());
    expect(screen.getByText('PIN screen')).toBeTruthy();
    await waitFor(() => expect(sentTokens()).toEqual([token]));
  });

  it('sends a sign-out made offline from the PIN screen when the till is online', async () => {
    await openTill();
    act(() => useOfflineQueueStore.setState({ online: false }));
    act(() => useEmployeeSessionStore.getState().endSession());
    expect(screen.getByText('PIN screen')).toBeTruthy();
    expect(pinSignOut).not.toHaveBeenCalled();
    act(() => useOfflineQueueStore.setState({ online: true }));
    await waitFor(() => expect(sentTokens()).toEqual([token]));
  });

  /** Reassign in Settings, or a register removed in Dash, opens the picker. */
  function chooseRegister(name: string): void {
    act(() => useTerminalContextStore.getState().clearTerminalContext());
    fireEvent.click(screen.getByRole('button', { name }));
  }

  it('keeps the sign-in at another register here, and signs out from that one', async () => {
    await openTill();
    chooseRegister('Use the other register');
    expect(await screen.findByText('Selling')).toBeTruthy();
    expect(pinRegister).toHaveBeenCalledWith({ operatorToken: token, terminalId: '13' });
    await waitFor(() =>
      expect(useEmployeeSessionStore.getState().employee?.operatorToken).toBe(movedToken)
    );
    expect(pinSignOut).not.toHaveBeenCalled();
    act(() => useEmployeeSessionStore.getState().endSession());
    await waitFor(() => expect(sentTokens()).toEqual([movedToken]));
  });

  it('keeps the sign-in when the server cannot name the new register', async () => {
    await openTill();
    pinRegister.mockRejectedValueOnce(Object.assign(new Error('Not found'), { statusCode: 404 }));
    chooseRegister('Use the other register');
    expect(await screen.findByText('Selling')).toBeTruthy();
    act(() => useEmployeeSessionStore.getState().endSession());
    await waitFor(() => expect(sentTokens()).toEqual([token]));
  });

  it('names the register chosen last, whichever answer comes first', async () => {
    await openTill();
    const answers: Array<(value: unknown) => void> = [];
    pinRegister.mockImplementation(() => new Promise((resolve) => answers.push(resolve)));
    chooseRegister('Use the other register');
    chooseRegister('Use a third register');
    const thirdToken = makeTestJwt({ ...claims, tid: 15 });
    await act(async () => answers[0]({ operatorToken: movedToken }));
    await act(async () => answers[1]({ operatorToken: thirdToken }));
    expect(useEmployeeSessionStore.getState().employee?.operatorToken).toBe(thirdToken);
  });

  it('never brings back someone who signed out while the register was changing', async () => {
    await openTill();
    let answer: (value: unknown) => void = () => undefined;
    pinRegister.mockReturnValueOnce(new Promise((resolve) => (answer = resolve)));
    chooseRegister('Use the other register');
    act(() => useEmployeeSessionStore.getState().endSession());
    await act(async () => answer({ operatorToken: movedToken }));
    expect(useEmployeeSessionStore.getState()).toMatchObject({ employee: null, isActive: false });
    await waitFor(() => expect(sentTokens()).toEqual([token]));
  });

  it('still asks for the PIN at another location', async () => {
    await openTill();
    chooseRegister('Use a register elsewhere');
    expect(await screen.findByText('PIN screen')).toBeTruthy();
    expect(pinRegister).not.toHaveBeenCalled();
    await waitFor(() => expect(sentTokens()).toEqual([token]));
  });
});
