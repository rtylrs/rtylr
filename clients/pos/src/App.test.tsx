import { act, cleanup, fireEvent, render, screen, waitFor } from '@testing-library/react';
import { MemoryRouter } from 'react-router-dom';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { clearTestBusinessToken, makeTestJwt, setTestBusinessToken } from './test/tokenHelper';

const pinSignOut = vi.hoisted(() => vi.fn());

vi.mock('@voxire/api', async (importOriginal) => ({
  ...(await importOriginal<typeof import('@voxire/api')>()),
  createOneKitClient: () => ({ pinSignOut }),
}));
vi.mock('./shared/services/settings/loadPOSSettings', () => ({ loadPOSSettings: async () => undefined }));
vi.mock('./shared/services/auth/sessionRestore', () => ({ restoreUserSessionFromCookie: vi.fn() }));
vi.mock('./shared/services/desktop/autoUpdater', () => ({ runDesktopAutoUpdater: vi.fn() }));
vi.mock('./features/open-session/RegisterSessionGate', () => ({ default: () => <p>Selling</p> }));
vi.mock('./features/login', () => ({ default: () => <p>PIN screen</p> }));
vi.mock('./features/login/LocationSelect', () => ({
  default: ({ onComplete }: { onComplete: (location: number, terminal: number) => void }) => (
    <button onClick={() => onComplete(3, 13)}>Use the other register</button>
  ),
}));

import App from './App';
import { useEmployeeSessionStore, type Employee } from './shared/stores/employeeSessionStore';
import { useOfflineQueueStore } from './shared/stores/offlineQueueStore';
import { useTerminalContextStore } from './shared/stores/terminalContextStore';

const token = makeTestJwt({ bid: 101, did: 1, uid: 42, exp: Math.floor(Date.now() / 1000) + 3600 });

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
    <MemoryRouter>
      <App />
    </MemoryRouter>
  );
  await screen.findByText('Selling');
  expect(pinSignOut).not.toHaveBeenCalled();
}

const sentTokens = (): unknown[] => pinSignOut.mock.calls.map(([row]) => row.operatorToken);

describe('App sign-outs', () => {
  beforeEach(() => {
    localStorage.clear();
    setTestBusinessToken(101);
    pinSignOut.mockReset().mockResolvedValue({ success: true });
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

  it('asks for a PIN again at another register, whose lines would name the old one', async () => {
    await openTill();
    act(() => useTerminalContextStore.getState().clearTerminalContext());
    fireEvent.click(screen.getByRole('button', { name: 'Use the other register' }));
    expect(await screen.findByText('PIN screen')).toBeTruthy();
    expect(useTerminalContextStore.getState().terminalId).toBe(13);
    await waitFor(() => expect(sentTokens()).toEqual([token]));
  });
});
