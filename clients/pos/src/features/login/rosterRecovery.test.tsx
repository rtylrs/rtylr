import React from 'react';
import { cleanup, fireEvent, render, screen, waitFor } from '@testing-library/react';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import PinLogin from './index';

const getLocationRoster = vi.hoisted(() => vi.fn());
const assignLocation = vi.hoisted(() => vi.fn());
const resetPIN = vi.hoisted(() => vi.fn());
const clearTerminalContext = vi.hoisted(() => vi.fn());

const userState = vi.hoisted(() => ({
  userId: '10' as string | null,
  effectiveAccess: { isOwner: true, isAdmin: false, apps: [] } as {
    isOwner: boolean;
    isAdmin: boolean;
    apps?: Array<{ appId: string; hasAccess: boolean; permissions?: string[] }>;
  } | null,
}));

vi.mock('@voxire/api', () => ({
  createOneKitClient: () => ({
    getLocationRoster,
    assignLocation,
    resetPIN,
  }),
}));

vi.mock('sonner', () => ({ toast: { error: vi.fn(), success: vi.fn() } }));

vi.mock('../../shared/stores/employeeSessionStore', () => ({
  useEmployeeSessionStore: (selector: (s: Record<string, unknown>) => unknown) =>
    selector({
      authenticatePin: vi.fn(),
      loading: false,
      error: null,
      clearError: vi.fn(),
    }),
}));

vi.mock('../../shared/stores/terminalContextStore', () => ({
  useTerminalContextStore: (selector: (s: Record<string, unknown>) => unknown) =>
    selector({
      locationId: 7,
      terminalId: 12,
      clearTerminalContext,
    }),
}));

vi.mock('../../shared/stores/userStore', () => ({
  useUserStore: (selector: (s: typeof userState) => unknown) => selector(userState),
}));

vi.mock('../../shared/components/RtylrWordmark', () => ({ RtylrWordmark: () => <span>rtylr</span> }));

describe('PinLogin roster recovery', () => {
  beforeEach(() => {
    vi.clearAllMocks();
    userState.userId = '10';
    userState.effectiveAccess = { isOwner: true, isAdmin: false };
  });

  afterEach(() => {
    cleanup();
  });

  it('clears stale terminal context when roster returns 404 for another workspace location', async () => {
    getLocationRoster.mockRejectedValueOnce(Object.assign(new Error('Location not found'), { status: 404 }));

    render(<PinLogin />);

    await waitFor(() => expect(clearTerminalContext).toHaveBeenCalledTimes(1));
  });

  it('offers Switch location and Add myself actions for an owner on an empty roster', async () => {
    getLocationRoster
      .mockResolvedValueOnce({ roster: [] })
      .mockResolvedValueOnce({
        roster: [{ userId: 10, name: 'Voxire Owner', hasPin: false, isManager: true, posRole: '' }],
      });
    assignLocation.mockResolvedValueOnce({ id: 1 });

    render(<PinLogin />);

    const addSelf = await screen.findByRole('button', { name: 'Add myself to this location' });
    expect(screen.getByRole('button', { name: 'Switch location' })).toBeTruthy();

    fireEvent.click(addSelf);

    await waitFor(() =>
      expect(assignLocation).toHaveBeenCalledWith({
        userId: '10',
        locationId: '7',
        canManagePosUsers: true,
        canManageTerminals: true,
        canViewReports: true,
      })
    );
    expect(await screen.findByText('Voxire Owner')).toBeTruthy();
  });

  it('lets any operator switch locations from an empty roster without self-assign for non-admins', async () => {
    userState.effectiveAccess = { isOwner: false, isAdmin: false };
    getLocationRoster.mockResolvedValueOnce({ roster: [] });

    render(<PinLogin />);

    expect(await screen.findByText('No staff assigned to this location yet.')).toBeTruthy();
    expect(screen.queryByRole('button', { name: 'Add myself to this location' })).toBeNull();

    fireEvent.click(screen.getByRole('button', { name: 'Switch location' }));
    expect(clearTerminalContext).toHaveBeenCalledTimes(1);
  });

  it('lets a POS Admin or location manager clear a cashier PIN and returns to Set up PIN', async () => {
    userState.userId = '10';
    userState.effectiveAccess = {
      isOwner: false,
      isAdmin: false,
      apps: [{ appId: 'pos', hasAccess: true, permissions: ['pos:employees:manage'] }],
    };
    getLocationRoster
      .mockResolvedValueOnce({
        roster: [
          { userId: 10, name: 'Lina Daher', hasPin: true, isManager: true, posRole: 'manager' },
          { userId: 23, name: 'Fadi Karam', hasPin: true, isManager: false, posRole: 'cashier' },
        ],
      })
      .mockResolvedValueOnce({
        roster: [
          { userId: 10, name: 'Lina Daher', hasPin: true, isManager: true, posRole: 'manager' },
          { userId: 23, name: 'Fadi Karam', hasPin: false, isManager: false, posRole: 'cashier' },
        ],
      });
    resetPIN.mockResolvedValueOnce({ success: true });

    render(<PinLogin />);

    fireEvent.click(await screen.findByText('Fadi Karam'));
    fireEvent.click(screen.getByRole('button', { name: 'Reset PIN' }));
    expect(
      screen.getByText("Clear Fadi Karam's PIN? They will choose a new PIN on next sign-in.")
    ).toBeTruthy();

    fireEvent.click(screen.getByRole('button', { name: 'Confirm reset' }));

    await waitFor(() =>
      expect(resetPIN).toHaveBeenCalledWith({ userId: '23', locationId: '7', terminalId: '12' })
    );
    expect(await screen.findByText('Set up PIN')).toBeTruthy();
  });

  it('returns to the register choice when the register is gone at a PIN reset', async () => {
    getLocationRoster.mockResolvedValue({
      roster: [
        { userId: 23, name: 'Fadi Karam', hasPin: true, isManager: false, posRole: 'cashier' },
      ],
    });
    resetPIN.mockRejectedValueOnce(
      Object.assign(new Error('Register not found'), { statusCode: 404 })
    );
    render(<PinLogin />);
    fireEvent.click(await screen.findByText('Fadi Karam'));
    fireEvent.click(screen.getByRole('button', { name: 'Reset PIN' }));
    fireEvent.click(screen.getByRole('button', { name: 'Confirm reset' }));
    await waitFor(() => expect(clearTerminalContext).toHaveBeenCalledTimes(1));
  });

  it('hides Reset PIN for a regular cashier without manager or POS Admin access', async () => {
    userState.userId = '23';
    userState.effectiveAccess = {
      isOwner: false,
      isAdmin: false,
      apps: [{ appId: 'pos', hasAccess: true, permissions: ['pos:orders:create'] }],
    };
    getLocationRoster.mockResolvedValueOnce({
      roster: [
        { userId: 23, name: 'Fadi Karam', hasPin: true, isManager: false, posRole: 'cashier' },
      ],
    });

    render(<PinLogin />);

    fireEvent.click(await screen.findByText('Fadi Karam'));
    expect(screen.queryByRole('button', { name: 'Reset PIN' })).toBeNull();
  });
});
