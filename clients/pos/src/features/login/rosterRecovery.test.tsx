import React from 'react';
import { cleanup, fireEvent, render, screen, waitFor } from '@testing-library/react';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import PinLogin from './index';

const getLocationRoster = vi.hoisted(() => vi.fn());
const assignLocation = vi.hoisted(() => vi.fn());
const clearTerminalContext = vi.hoisted(() => vi.fn());

const userState = vi.hoisted(() => ({
  userId: '10' as string | null,
  effectiveAccess: { isOwner: true, isAdmin: false } as { isOwner: boolean; isAdmin: boolean } | null,
}));

vi.mock('@voxire/api', () => ({
  createOneKitClient: () => ({
    getLocationRoster,
    assignLocation,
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
});
