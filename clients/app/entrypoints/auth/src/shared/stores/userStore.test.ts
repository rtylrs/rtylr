import { describe, it, expect, beforeEach, vi } from 'vitest';

const { mockGetCookie, mockHoldSession, mockRevoke } = vi.hoisted(() => {
  const mockRevoke = vi.fn();
  return {
    mockGetCookie: vi.fn<(name: string) => string | null>(() => null),
    mockHoldSession: vi.fn(() => ({ revoke: mockRevoke, restore: vi.fn() })),
    mockRevoke,
  };
});

vi.mock('@voxire/auth', () => ({
  getCookie: mockGetCookie,
  holdSession: mockHoldSession,
}));

import { useUserStore } from './userStore';

const { getState } = useUserStore;

beforeEach(() => {
  vi.clearAllMocks();
  useUserStore.setState({
    token: null,
    isAuthenticated: false,
    loading: false,
    error: null,
  });
});

describe('userStore (auth)', () => {
  it('has correct initial state', () => {
    expect(getState().token).toBeNull();
    expect(getState().isAuthenticated).toBe(false);
    expect(getState().loading).toBe(false);
    expect(getState().error).toBeNull();
  });

  it('login sets isAuthenticated and clears loading and error', () => {
    getState().setLoading(true);
    getState().setError('some error');
    getState().login();

    expect(getState().isAuthenticated).toBe(true);
    expect(getState().loading).toBe(false);
    expect(getState().error).toBeNull();
  });

  it('login sets token to null (cookie only)', () => {
    getState().login();
    expect(getState().token).toBeNull();
  });

  it('logout clears all auth state', () => {
    getState().login();

    getState().logout();

    expect(getState().isAuthenticated).toBe(false);
    expect(getState().loading).toBe(false);
    expect(getState().error).toBeNull();
    expect(getState().token).toBeNull();
  });

  it('clearError clears error', () => {
    getState().setError('something went wrong');
    getState().clearError();
    expect(getState().error).toBeNull();
  });

  it('setLoading sets loading state', () => {
    getState().setLoading(true);
    expect(getState().loading).toBe(true);

    getState().setLoading(false);
    expect(getState().loading).toBe(false);
  });

  it('setError sets error message', () => {
    getState().setError('Network error');
    expect(getState().error).toBe('Network error');
  });

  it('setError with null clears error', () => {
    getState().setError('error');
    getState().setError(null);
    expect(getState().error).toBeNull();
  });

  it('getToken calls getCookie', () => {
    mockGetCookie.mockReturnValueOnce('my-token');

    const token = getState().getToken();
    expect(token).toBe('my-token');
    expect(mockGetCookie).toHaveBeenCalledWith('token');
  });

  it('getToken returns null when no cookie', () => {
    const token = getState().getToken();
    expect(token).toBeNull();
  });

  it('logout takes the session off this browser and ends it on the server', () => {
    getState().login();
    getState().logout();

    expect(mockHoldSession).toHaveBeenCalledTimes(1);
    expect(mockRevoke).toHaveBeenCalledTimes(1);
  });
});
