import React from 'react';
import { act, cleanup, fireEvent, render, screen, waitFor } from '@testing-library/react';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { switchLanguage } from '../../test/i18n';
import LocationSelect from './LocationSelect';

const accessClient = vi.hoisted(() => ({
  getMyLocations: vi.fn(),
}));

const locationClient = vi.hoisted(() => ({
  listLocations: vi.fn(),
  createLocation: vi.fn(),
}));

const terminalClient = vi.hoisted(() => ({
  listTerminals: vi.fn(),
  createTerminal: vi.fn(),
}));

const mockToast = vi.hoisted(() => ({
  error: vi.fn(),
}));

const mockUser = vi.hoisted(() => ({
  effectiveAccess: { isOwner: true, isAdmin: false } as {
    isOwner: boolean;
    isAdmin: boolean;
    apps?: { appId: string; licensed: boolean; hasAccess: boolean; permissions?: string[] }[];
  } | null,
}));

vi.mock('../../shared/stores/userStore', () => ({
  useUserStore: (selector: (s: { effectiveAccess: typeof mockUser.effectiveAccess }) => unknown) =>
    selector(mockUser),
}));

vi.mock('@voxire/api', () => ({
  createOneKitClient: vi.fn((client: { name?: string }) => {
    if (client.name === 'AccessServiceClient') return accessClient;
    if (client.name === 'LocationServiceClient') return locationClient;
    if (client.name === 'TerminalServiceClient') return terminalClient;
    return {};
  }),
}));

vi.mock('sonner', () => ({
  toast: mockToast,
}));

describe('LocationSelect', () => {
  beforeEach(() => {
    vi.clearAllMocks();
    mockUser.effectiveAccess = { isOwner: true, isAdmin: false };
  });

  afterEach(() => {
    cleanup();
  });

  it('shows a load error when the assigned locations cannot be loaded', async () => {
    accessClient.getMyLocations.mockRejectedValue(new Error('assigned failed'));
    locationClient.listLocations.mockResolvedValue({ locations: [{ id: 3, name: 'HQ' }] });

    render(<LocationSelect onComplete={vi.fn()} />);

    expect(
      await screen.findByText('Unable to load locations. Check your connection and try again.'),
    ).toBeTruthy();
    expect(screen.queryByText('HQ')).toBeNull();
  });

  it('lists only the locations a cashier is assigned to', async () => {
    mockUser.effectiveAccess = { isOwner: false, isAdmin: false };
    accessClient.getMyLocations.mockResolvedValue({
      locations: [
        { locationId: 4, name: 'Mar Mikhael' },
        { locationId: 5, name: 'Hamra' },
      ],
    });
    locationClient.listLocations.mockResolvedValue({
      locations: [
        { id: 4, name: 'Mar Mikhael' },
        { id: 5, name: 'Hamra' },
        { id: 6, name: 'Dekwaneh' },
      ],
    });

    render(<LocationSelect onComplete={vi.fn()} />);

    expect(await screen.findByText('Mar Mikhael')).toBeTruthy();
    expect(screen.getByText('Hamra')).toBeTruthy();
    expect(screen.queryByText('Dekwaneh')).toBeNull();
    expect(locationClient.listLocations).not.toHaveBeenCalled();
  });

  it('takes a cashier with one assigned location straight to its terminals', async () => {
    mockUser.effectiveAccess = { isOwner: false, isAdmin: false };
    accessClient.getMyLocations.mockResolvedValue({
      locations: [{ locationId: 4, name: 'Mar Mikhael' }],
    });
    locationClient.listLocations.mockResolvedValue({
      locations: [
        { id: 4, name: 'Mar Mikhael' },
        { id: 5, name: 'Hamra' },
      ],
    });
    terminalClient.listTerminals.mockResolvedValue({ terminals: [] });

    render(<LocationSelect onComplete={vi.fn()} />);

    expect(await screen.findByText('Select terminal at Mar Mikhael')).toBeTruthy();
    expect(screen.queryByText('Back to locations')).toBeNull();
    expect(screen.queryByText('Hamra')).toBeNull();
  });

  it('lists every location the server returns for an owner', async () => {
    accessClient.getMyLocations.mockResolvedValue({
      locations: [
        { locationId: 6, name: 'Dekwaneh' },
        { locationId: 5, name: 'Hamra' },
        { locationId: 4, name: 'Mar Mikhael' },
      ],
    });

    render(<LocationSelect onComplete={vi.fn()} />);

    expect(await screen.findByText('Dekwaneh')).toBeTruthy();
    expect(screen.getByText('Hamra')).toBeTruthy();
    expect(screen.getByText('Mar Mikhael')).toBeTruthy();
    expect(screen.getByText('Add location')).toBeTruthy();
  });

  it('shows the first-location setup form when no locations exist anywhere', async () => {
    accessClient.getMyLocations.mockResolvedValue({ locations: [] });
    locationClient.listLocations.mockResolvedValue({ locations: [] });

    render(<LocationSelect onComplete={vi.fn()} />);

    expect(
      await screen.findByPlaceholderText('Location name (e.g. Downtown Cafe)'),
    ).toBeTruthy();
    expect(screen.getByText("Welcome! Let's set up your first location")).toBeTruthy();
  });

  it('creates the first location and advances to terminal registration', async () => {
    accessClient.getMyLocations.mockResolvedValue({ locations: [] });
    locationClient.listLocations.mockResolvedValue({ locations: [] });
    locationClient.createLocation.mockResolvedValue({ locationId: 7, message: 'ok' });
    terminalClient.listTerminals.mockResolvedValue({ terminals: [] });

    render(<LocationSelect onComplete={vi.fn()} />);

    fireEvent.change(await screen.findByPlaceholderText('Location name (e.g. Downtown Cafe)'), {
      target: { value: 'Downtown Cafe' },
    });
    fireEvent.click(screen.getByText('Create location'));

    expect(await screen.findByText('Register this terminal')).toBeTruthy();
    expect(locationClient.createLocation).toHaveBeenCalledWith({
      name: 'Downtown Cafe',
      address: '',
      phone: '',
      isActive: true,
    });
    // Terminal name pre-filled for first-run flow
    const terminalInput = screen.getByPlaceholderText(
      'Terminal name (e.g. Register 1)',
    ) as HTMLInputElement;
    expect(terminalInput.value).toBe('Register 1');
  });

  it('reports a failed location create without leaving the form', async () => {
    accessClient.getMyLocations.mockResolvedValue({ locations: [] });
    locationClient.listLocations.mockResolvedValue({ locations: [] });
    locationClient.createLocation.mockRejectedValue(new Error('Failed to create location'));

    render(<LocationSelect onComplete={vi.fn()} />);

    fireEvent.change(await screen.findByPlaceholderText('Location name (e.g. Downtown Cafe)'), {
      target: { value: 'Downtown Cafe' },
    });
    fireEvent.click(screen.getByText('Create location'));

    await waitFor(() =>
      expect(mockToast.error).toHaveBeenCalledWith('Failed to create location'),
    );
    expect(screen.getByPlaceholderText('Location name (e.g. Downtown Cafe)')).toBeTruthy();
  });

  it('offers an Add location button alongside existing locations', async () => {
    accessClient.getMyLocations.mockResolvedValue({
      locations: [
        { id: 1, name: 'Main' },
        { id: 2, name: 'Uptown' },
      ],
    });
    locationClient.listLocations.mockResolvedValue({ locations: [] });

    render(<LocationSelect onComplete={vi.fn()} />);

    fireEvent.click(await screen.findByText('Add location'));

    expect(screen.getByText('Add a new location')).toBeTruthy();
    fireEvent.click(screen.getByRole('button', { name: 'Back to locations' }));
    expect(screen.getByText('Main')).toBeTruthy();
  });

  it('does not offer location creation to a store manager', async () => {
    mockUser.effectiveAccess = { isOwner: false, isAdmin: false };
    accessClient.getMyLocations.mockResolvedValue({
      locations: [
        { id: 1, name: 'Main' },
        { id: 2, name: 'Uptown' },
      ],
    });
    locationClient.listLocations.mockResolvedValue({ locations: [] });

    render(<LocationSelect onComplete={vi.fn()} />);

    expect(await screen.findByText('Main')).toBeTruthy();
    expect(screen.queryByText('Add location')).toBeNull();
  });

  it('tells an unassigned store manager to ask their owner instead of showing a create form', async () => {
    mockUser.effectiveAccess = { isOwner: false, isAdmin: false };
    accessClient.getMyLocations.mockResolvedValue({ locations: [] });
    locationClient.listLocations.mockResolvedValue({ locations: [] });

    render(<LocationSelect onComplete={vi.fn()} />);

    expect(await screen.findByText('No locations assigned yet')).toBeTruthy();
    expect(screen.queryByPlaceholderText('Location name (e.g. Downtown Cafe)')).toBeNull();
  });

  it('shows a terminal load error when terminals cannot be loaded for a location', async () => {
    accessClient.getMyLocations.mockResolvedValue({
      locations: [
        { id: 1, name: 'Main' },
        { id: 2, name: 'Uptown' },
      ],
    });
    locationClient.listLocations.mockResolvedValue({ locations: [] });
    terminalClient.listTerminals.mockRejectedValue(new Error('terminals failed'));

    render(<LocationSelect onComplete={vi.fn()} />);

    fireEvent.click(await screen.findByText('Main'));

    expect(
      await screen.findByText('Unable to load terminals. Check your connection and try again.'),
    ).toBeTruthy();
  });

  it('reports invalid terminal create responses and does not complete setup', async () => {
    const onComplete = vi.fn();
    accessClient.getMyLocations.mockResolvedValue({
      locations: [
        { id: 1, name: 'Main' },
        { id: 2, name: 'Uptown' },
      ],
    });
    locationClient.listLocations.mockResolvedValue({ locations: [] });
    terminalClient.listTerminals.mockResolvedValue({ terminals: [] });
    terminalClient.createTerminal.mockResolvedValue({ terminalId: 'draft' });

    render(<LocationSelect onComplete={onComplete} />);

    fireEvent.click(await screen.findByText('Main'));
    const input = await screen.findByPlaceholderText('Terminal name (e.g. Register 1)');
    fireEvent.change(input, { target: { value: 'Register 1' } });
    fireEvent.click(screen.getByText('Add'));

    await waitFor(() =>
      expect(mockToast.error).toHaveBeenCalledWith(
        'Terminal registration did not return a valid terminal ID.',
      ),
    );
    expect(onComplete).not.toHaveBeenCalled();
  });

  it('tells a cashier to ask an owner or POS admin instead of offering terminal registration', async () => {
    mockUser.effectiveAccess = {
      isOwner: false,
      isAdmin: false,
      apps: [
        { appId: 'pos', licensed: true, hasAccess: true, permissions: ['pos:orders:view', 'pos:orders:create'] },
      ],
    };
    accessClient.getMyLocations.mockResolvedValue({ locations: [{ locationId: 4, name: 'Mar Mikhael' }] });
    locationClient.listLocations.mockResolvedValue({ locations: [] });
    terminalClient.listTerminals.mockResolvedValue({ terminals: [] });

    render(<LocationSelect onComplete={vi.fn()} />);

    expect(
      await screen.findByText(
        'Only an owner or a POS admin can register a terminal. Ask one to register this device.',
      ),
    ).toBeTruthy();
    expect(screen.queryByPlaceholderText('Terminal name (e.g. Register 1)')).toBeNull();
  });

  it('offers terminal registration to a role that manages terminals', async () => {
    mockUser.effectiveAccess = {
      isOwner: false,
      isAdmin: false,
      apps: [
        { appId: 'pos', licensed: true, hasAccess: true, permissions: ['pos:orders:view', 'pos:terminals:manage'] },
      ],
    };
    accessClient.getMyLocations.mockResolvedValue({ locations: [{ locationId: 4, name: 'Mar Mikhael' }] });
    locationClient.listLocations.mockResolvedValue({ locations: [] });
    terminalClient.listTerminals.mockResolvedValue({ terminals: [] });

    render(<LocationSelect onComplete={vi.fn()} />);

    expect(await screen.findByPlaceholderText('Terminal name (e.g. Register 1)')).toBeTruthy();
    expect(screen.queryByText(/Only an owner or a POS admin/)).toBeNull();
  });

  it('does not offer terminal registration through an unlicensed POS app', async () => {
    mockUser.effectiveAccess = {
      isOwner: false,
      isAdmin: false,
      apps: [
        { appId: 'pos', licensed: false, hasAccess: true, permissions: ['pos:orders:view', 'pos:terminals:manage'] },
      ],
    };
    accessClient.getMyLocations.mockResolvedValue({ locations: [{ locationId: 4, name: 'Mar Mikhael' }] });
    locationClient.listLocations.mockResolvedValue({ locations: [] });
    terminalClient.listTerminals.mockResolvedValue({ terminals: [] });

    render(<LocationSelect onComplete={vi.fn()} />);

    expect(await screen.findByText(/Only an owner or a POS admin/)).toBeTruthy();
    expect(screen.queryByPlaceholderText('Terminal name (e.g. Register 1)')).toBeNull();
  });

  it('explains a registration refused because the member is not assigned to the location', async () => {
    const onComplete = vi.fn();
    accessClient.getMyLocations.mockResolvedValue({ locations: [{ locationId: 4, name: 'Mar Mikhael' }] });
    locationClient.listLocations.mockResolvedValue({ locations: [] });
    terminalClient.listTerminals.mockResolvedValue({ terminals: [] });
    terminalClient.createTerminal.mockRejectedValue(
      Object.assign(new Error('Not assigned to this location'), {
        statusCode: 403,
        code: 'POS_NOT_ASSIGNED_TO_LOCATION',
      }),
    );

    render(<LocationSelect onComplete={onComplete} />);

    const input = await screen.findByPlaceholderText('Terminal name (e.g. Register 1)');
    fireEvent.change(input, { target: { value: 'Register 1' } });
    fireEvent.click(screen.getByText('Add'));

    await waitFor(() =>
      expect(mockToast.error).toHaveBeenCalledWith(
        'You are not assigned to this location, so you cannot register a terminal here.',
      ),
    );
    expect(onComplete).not.toHaveBeenCalled();
  });

  it('explains a registration refused because the role does not cover the location', async () => {
    accessClient.getMyLocations.mockResolvedValue({ locations: [{ locationId: 4, name: 'Mar Mikhael' }] });
    locationClient.listLocations.mockResolvedValue({ locations: [] });
    terminalClient.listTerminals.mockResolvedValue({ terminals: [] });
    terminalClient.createTerminal.mockRejectedValue(
      Object.assign(new Error("You don't have permission to access this resource"), { statusCode: 403 }),
    );

    render(<LocationSelect onComplete={vi.fn()} />);

    const input = await screen.findByPlaceholderText('Terminal name (e.g. Register 1)');
    fireEvent.change(input, { target: { value: 'Register 1' } });
    fireEvent.click(screen.getByText('Add'));

    await waitFor(() =>
      expect(mockToast.error).toHaveBeenCalledWith('Your role cannot register terminals at this location.'),
    );
  });

  const failed = () => Promise.reject(new Error('Network Error'));
  /** A request that waits until the test answers it. */
  function held<T>() {
    let answer!: (value: T) => void;
    const promise = new Promise<T>((resolve) => {
      answer = resolve;
    });
    return { promise, answer };
  }
  const main = { locationId: 1, name: 'Main' };
  const uptown = { locationId: 2, name: 'Uptown' };
  const till = (id: number, branchId: number, name: string) => ({
    id: String(id),
    branchId: String(branchId),
    name,
    type: 'pos',
    isActive: true,
  });

  it('loads the terminals again once from the retry button and shows that it is loading', async () => {
    accessClient.getMyLocations.mockResolvedValue({ locations: [main, uptown] });
    terminalClient.listTerminals.mockImplementationOnce(failed);
    render(<LocationSelect onComplete={vi.fn()} />);
    fireEvent.click(await screen.findByText('Main'));

    const retry = await screen.findByRole('button', { name: 'Retry' });
    const again = held<unknown>();
    terminalClient.listTerminals.mockReturnValueOnce(again.promise);
    retry.focus();
    fireEvent.click(retry);

    const loading = await screen.findByRole('button', { name: 'Loading…' });
    expect(loading.getAttribute('aria-busy')).toBe('true');
    expect(document.activeElement).toBe(loading);
    expect(screen.getByRole('button', { name: 'Back to locations' })).toBeTruthy();
    fireEvent.click(loading);
    expect(terminalClient.listTerminals).toHaveBeenCalledTimes(2);

    again.answer({ terminals: [till(9, 1, 'Front till')] });
    expect(await screen.findByText('Front till')).toBeTruthy();
    expect(screen.queryByText(/Unable to load terminals/)).toBeNull();
  });

  it('can retry again after a retry that failed', async () => {
    accessClient.getMyLocations.mockResolvedValue({ locations: [main, uptown] });
    terminalClient.listTerminals.mockImplementation(failed);
    render(<LocationSelect onComplete={vi.fn()} />);
    fireEvent.click(await screen.findByText('Main'));

    fireEvent.click(await screen.findByRole('button', { name: 'Retry' }));
    fireEvent.click(await screen.findByRole('button', { name: 'Retry' }));

    await waitFor(() => expect(terminalClient.listTerminals).toHaveBeenCalledTimes(3));
    expect(await screen.findByRole('button', { name: 'Retry' })).toBeTruthy();
  });

  it('offers a person with one location the way back when the terminals fail to load', async () => {
    mockUser.effectiveAccess = { isOwner: false, isAdmin: false };
    accessClient.getMyLocations.mockResolvedValue({ locations: [main] });
    terminalClient.listTerminals.mockImplementationOnce(failed);
    render(<LocationSelect onComplete={vi.fn()} />);

    fireEvent.click(await screen.findByRole('button', { name: 'Back to locations' }));

    expect(screen.getByText('Select your location')).toBeTruthy();
    expect(screen.getByText('Main')).toBeTruthy();
  });

  it('drops the answer of a retry when the person went to another location', async () => {
    accessClient.getMyLocations.mockResolvedValue({ locations: [main, uptown] });
    terminalClient.listTerminals.mockImplementationOnce(failed);
    render(<LocationSelect onComplete={vi.fn()} />);
    fireEvent.click(await screen.findByText('Main'));
    const late = held<unknown>();
    terminalClient.listTerminals.mockReturnValueOnce(late.promise);
    fireEvent.click(await screen.findByRole('button', { name: 'Retry' }));

    fireEvent.click(screen.getByRole('button', { name: 'Back to locations' }));
    terminalClient.listTerminals.mockResolvedValueOnce({ terminals: [till(8, 2, 'Uptown till')] });
    fireEvent.click(screen.getByText('Uptown'));
    expect(await screen.findByText('Uptown till')).toBeTruthy();
    await act(async () => late.answer({ terminals: [till(9, 1, 'Front till')] }));

    expect(screen.getByText('Uptown till')).toBeTruthy();
    expect(screen.queryByText('Front till')).toBeNull();
  });

  it('loads the locations again from the retry button', async () => {
    accessClient.getMyLocations.mockImplementationOnce(failed);
    render(<LocationSelect onComplete={vi.fn()} />);
    const retry = await screen.findByRole('button', { name: 'Retry' });
    accessClient.getMyLocations.mockResolvedValueOnce({ locations: [main, uptown] });
    fireEvent.click(retry);

    expect(await screen.findByText('Uptown')).toBeTruthy();
    expect(screen.queryByText(/Unable to load locations/)).toBeNull();
    expect(accessClient.getMyLocations).toHaveBeenCalledTimes(2);
  });

  it.each([
    ['ar', 'إعادة المحاولة', 'تعذّر تحميل الأجهزة. تحقّق من اتصالك وحاول مجددًا.'],
    ['fr', 'Réessayer', 'Impossible de charger les terminaux. Vérifiez votre connexion et réessayez.'],
  ] as const)('offers the retry button in the language of the till (%s)', async (language, label, text) => {
    await switchLanguage(language);
    try {
      accessClient.getMyLocations.mockResolvedValue({ locations: [main] });
      terminalClient.listTerminals.mockImplementationOnce(failed);
      render(<LocationSelect onComplete={vi.fn()} />);

      expect(await screen.findByRole('button', { name: label })).toBeTruthy();
      expect(screen.getByText(text)).toBeTruthy();
    } finally {
      await switchLanguage('en');
    }
  });
});
