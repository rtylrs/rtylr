import path from 'node:path';
import type { ReactNode } from 'react';
import { render, screen, waitFor, within } from '@testing-library/react';
import userEvent from '@testing-library/user-event';
import { QueryClient, QueryClientProvider } from '@tanstack/react-query';
import { beforeEach, describe, expect, it, vi } from 'vitest';
import type { Location } from '@voxire/voxie/pos/location/v1/types';
import { initTestI18nFrom } from '../../../../../../test/i18nTestInstance';
import { createEffectiveAccess } from '../../../../../../test/effectiveAccess';
import { useUserStore } from '../../../../../shared/stores/userStore';

vi.mock('@voxire/components', () => ({ HelmetContainer: () => null }));

const client = vi.hoisted(() => ({
  listLocations: vi.fn(),
  createLocation: vi.fn(),
  updateLocation: vi.fn(),
}));

const warehouses = vi.hoisted(() => ({ listWarehouses: vi.fn() }));

vi.mock('../../../../../shared/lib/clients', () => ({
  posLocationClient: client,
  erpWarehouseClient: warehouses,
}));

import Locations from './Locations';

const locales = path.resolve(import.meta.dirname, '../../../../../locales');

const DOWNTOWN: Location = {
  id: '11',
  name: '[test] Downtown',
  address: 'Hamra St',
  phone: '01 234 567',
  isActive: true,
};
/** Inactive, as the API sends it: empty and false fields are left out. */
const HARBOUR: Location = { id: '12', name: '[test] Harbour' };

/** Text for `user.type`, which reads `[` and `{` as the start of a key name. */
const typed = (text: string): string => text.replace(/[[{]/g, '$&$&');

/** What the generated client throws for a refused request. */
const refused = (statusCode: number, body?: string): Error =>
  Object.assign(new Error('refused'), { statusCode, body });

const HAMRA_CAFE = { id: '21', name: '[test] Hamra Cafe', isActive: true };
const ROASTERY = { id: '22', name: '[test] Roastery', isActive: true };
const CLOSED = { id: '23', name: '[test] Closed' };

function renderPage(): void {
  const queryClient = new QueryClient({ defaultOptions: { queries: { retry: false } } });
  const wrapper = ({ children }: { children: ReactNode }): ReactNode => (
    <QueryClientProvider client={queryClient}>{children}</QueryClientProvider>
  );
  render(<Locations />, { wrapper });
}

function signIn(options: Parameters<typeof createEffectiveAccess>[1]): void {
  useUserStore.setState({ user: { effectiveAccess: createEffectiveAccess(undefined, options) } });
}

async function listRegion(): Promise<ReturnType<typeof within>> {
  const region = await screen.findByRole('region', { name: 'Your locations' });
  await within(region).findByText('[test] Downtown');
  return within(region);
}

function addRegion(): ReturnType<typeof within> {
  return within(screen.getByRole('region', { name: 'Add a location' }));
}

beforeEach(async () => {
  vi.clearAllMocks();
  await initTestI18nFrom(locales, 'en');
  client.listLocations.mockResolvedValue({ locations: [DOWNTOWN, HARBOUR] });
  client.createLocation.mockResolvedValue({ locationId: '13', message: 'ok' });
  client.updateLocation.mockResolvedValue({ message: 'ok' });
  // Without ERP access the warehouse choice is not offered.
  warehouses.listWarehouses.mockRejectedValue(refused(403));
});

describe('Settings > Business > Locations', () => {
  it('lists every location with its address and status', async () => {
    signIn({ isOwner: true });
    renderPage();
    const list = await listRegion();
    const rows = list.getAllByRole('listitem');
    expect(rows).toHaveLength(2);
    expect(within(rows[0]).getByText('Hamra St')).toBeTruthy();
    expect(within(rows[0]).getByText('01 234 567')).toBeTruthy();
    expect(within(rows[0]).getByText('Active')).toBeTruthy();
    expect(within(rows[1]).getByText('Inactive')).toBeTruthy();
    expect(list.getByRole('button', { name: 'Reactivate [test] Harbour' })).toBeTruthy();
  });

  it('lets an admin add a location without any app being set up', async () => {
    signIn({ isAdmin: true });
    const user = userEvent.setup();
    renderPage();
    await listRegion();
    const form = addRegion();
    await user.type(form.getByLabelText('Name'), typed('  [test] Airport  '));
    await user.type(form.getByLabelText('Address'), 'Terminal 1');
    await user.click(form.getByRole('button', { name: 'Add location' }));
    await waitFor(() =>
      expect(client.createLocation).toHaveBeenCalledWith({
        name: '[test] Airport',
        address: 'Terminal 1',
        phone: '',
        isActive: true,
      })
    );
    await waitFor(() => expect(addRegion().getByLabelText('Name')).toHaveProperty('value', ''));
    expect(client.listLocations).toHaveBeenCalledTimes(2);
  });

  it('checks the fields before sending them', async () => {
    signIn({ isOwner: true });
    const user = userEvent.setup();
    renderPage();
    await listRegion();
    const form = addRegion();
    await user.type(form.getByLabelText('Name'), '   ');
    await user.click(form.getByRole('button', { name: 'Add location' }));
    expect(form.getByRole('alert').textContent).toBe('Enter a name for the location.');
    expect(form.getByLabelText('Name').getAttribute('aria-invalid')).toBe('true');

    await user.type(form.getByLabelText('Name'), typed('[test] Kiosk'));
    await user.type(form.getByLabelText('Phone'), '1'.repeat(51));
    await user.click(form.getByRole('button', { name: 'Add location' }));
    expect(form.getByRole('alert').textContent).toBe('A phone number is at most 50 characters.');
    expect(client.createLocation).not.toHaveBeenCalled();
  });

  it('explains the plan limit in the reader language', async () => {
    await initTestI18nFrom(locales, 'ar');
    signIn({ isOwner: true });
    client.createLocation.mockRejectedValue(refused(402));
    const user = userEvent.setup();
    renderPage();
    const form = within(await screen.findByRole('region', { name: 'إضافة موقع' }));
    await user.type(form.getByLabelText('الاسم'), typed('[test] Third'));
    await user.click(form.getByRole('button', { name: 'إضافة الموقع' }));
    expect((await form.findByRole('alert')).textContent).toBe(
      'بلغت الحد الأقصى للمواقع في خطتك، بما فيها المواقع غير النشطة. غيّر الخطة من الفوترة لإضافة المزيد.'
    );
    expect(form.getByLabelText('الاسم')).toHaveProperty('value', '[test] Third');
  });

  it('renames a location and keeps it active', async () => {
    signIn({ isOwner: true });
    const user = userEvent.setup();
    renderPage();
    const list = await listRegion();
    await user.click(list.getByRole('button', { name: 'Edit [test] Downtown' }));
    const name = list.getByLabelText('Name');
    await user.clear(name);
    await user.type(name, typed('[test] Downtown Hamra'));
    await user.click(list.getByRole('button', { name: 'Save' }));
    await waitFor(() =>
      expect(client.updateLocation).toHaveBeenCalledWith({
        id: '11',
        body: {
          name: '[test] Downtown Hamra',
          address: 'Hamra St',
          phone: '01 234 567',
          isActive: true,
        },
      })
    );
    await waitFor(() => expect(list.queryByLabelText('Name')).toBeNull());
  });

  it('shows a refused edit in French and keeps the form open', async () => {
    await initTestI18nFrom(locales, 'fr');
    signIn({ isOwner: true });
    client.updateLocation.mockRejectedValue(refused(404));
    const user = userEvent.setup();
    renderPage();
    const list = within(await screen.findByRole('region', { name: 'Vos emplacements' }));
    await user.click(await list.findByRole('button', { name: 'Modifier [test] Downtown' }));
    await user.click(list.getByRole('button', { name: 'Enregistrer' }));
    expect((await list.findByRole('alert')).textContent).toBe(
      "Cet emplacement n'existe plus. Rechargez la page."
    );
    expect(list.getByLabelText('Nom')).toHaveProperty('value', '[test] Downtown');
  });

  it('deactivates a location instead of deleting it', async () => {
    signIn({ isOwner: true });
    const user = userEvent.setup();
    renderPage();
    const list = await listRegion();
    await user.click(list.getByRole('button', { name: 'Deactivate [test] Downtown' }));
    let dialog = within(await screen.findByRole('dialog', { name: 'Deactivate [test] Downtown?' }));
    expect(
      dialog.getByText(
        'It is hidden from the lists used to set up new tills and staff. Tills already set up there keep working, and cash drawers open there can still be closed. You can reactivate it at any time.'
      )
    ).toBeTruthy();
    await user.click(dialog.getByRole('button', { name: 'Cancel' }));
    await waitFor(() => expect(screen.queryByRole('dialog')).toBeNull());
    expect(client.updateLocation).not.toHaveBeenCalled();

    await user.click(list.getByRole('button', { name: 'Deactivate [test] Downtown' }));
    dialog = within(await screen.findByRole('dialog', { name: 'Deactivate [test] Downtown?' }));
    await user.click(dialog.getByRole('button', { name: 'Deactivate' }));
    await waitFor(() =>
      expect(client.updateLocation).toHaveBeenCalledWith({
        id: '11',
        body: {
          name: '[test] Downtown',
          address: 'Hamra St',
          phone: '01 234 567',
          isActive: false,
        },
      })
    );
    expect(list.queryByRole('button', { name: /delete/i })).toBeNull();

    await user.click(list.getByRole('button', { name: 'Reactivate [test] Harbour' }));
    await waitFor(() =>
      expect(client.updateLocation).toHaveBeenLastCalledWith({
        id: '12',
        body: { name: '[test] Harbour', address: '', phone: '', isActive: true },
      })
    );
  });

  it('asks before deactivating in the reader language', async () => {
    await initTestI18nFrom(locales, 'ar');
    signIn({ isAdmin: true });
    const user = userEvent.setup();
    renderPage();
    const list = within(await screen.findByRole('region', { name: 'مواقعك' }));
    await user.click(await list.findByRole('button', { name: 'إيقاف [test] Downtown' }));
    const dialog = within(await screen.findByRole('dialog', { name: 'إيقاف [test] Downtown؟' }));
    expect(
      dialog.getByText(
        'سيُخفى من القوائم المستخدمة لإعداد أجهزة نقاط بيع وموظفين جدد. تستمر أجهزة نقاط البيع المُعدّة فيه بالعمل، ويمكن إغلاق أدراج النقد المفتوحة فيه. يمكنك إعادة تفعيله في أي وقت.'
      )
    ).toBeTruthy();
    expect(client.updateLocation).not.toHaveBeenCalled();
  });

  it('shows members the list without controls that would be refused', async () => {
    signIn({ dashPermissions: ['hub:business:settings:view', 'hub:business:settings:manage'] });
    renderPage();
    const list = await listRegion();
    expect(
      screen.getByText(
        'Only the owner, admins and POS managers for the whole business can add or change locations.'
      )
    ).toBeTruthy();
    expect(screen.queryByRole('region', { name: 'Add a location' })).toBeNull();
    expect(list.queryByRole('button')).toBeNull();
  });

  it('says when the list could not be loaded and tries again', async () => {
    signIn({ isOwner: true });
    client.listLocations.mockRejectedValueOnce(refused(500));
    const user = userEvent.setup();
    renderPage();
    expect((await screen.findByRole('alert')).textContent).toBe(
      'The locations could not be loaded.'
    );
    await user.click(screen.getByRole('button', { name: 'Try again' }));
    await listRegion();
  });
});

describe('POS managers', () => {
  /** A POS manager, for the whole business or for one location, with ERP rights or not. */
  function signInPosManager(options: { oneLocation?: boolean; erp?: string[] } = {}): void {
    const access = createEffectiveAccess('pos', {
      permissions: ['pos:employees:manage', 'pos:orders:view'],
      appIds: options.erp ? ['pos', 'erp'] : ['pos'],
    });
    if (options.oneLocation) {
      access.apps[0]!.permissionScopes['pos:employees:manage'] = [
        { scopeType: 'pos_location', scopeId: '11' },
      ];
    }
    if (options.erp) {
      const erp = access.apps.find((app) => app.appId === 'erp')!;
      erp.permissions = options.erp as typeof erp.permissions;
      erp.permissionScopes = Object.fromEntries(options.erp.map((key) => [key, []]));
    }
    useUserStore.setState({ user: { effectiveAccess: access } });
  }

  // #2059 left the page read-only for them, though the server lets them add and edit.
  it('lets a POS manager for the whole business add and edit locations', async () => {
    signInPosManager();
    renderPage();
    const list = await listRegion();
    expect(screen.getByRole('region', { name: 'Add a location' })).toBeTruthy();
    expect(list.getAllByRole('button', { name: /edit/i }).length).toBeGreaterThan(0);
    expect(screen.queryByText(/can add or change locations/)).toBeNull();
  });

  it('keeps the page read-only for a POS manager of one location, as the server refuses', async () => {
    signInPosManager({ oneLocation: true });
    renderPage();
    const list = await listRegion();
    expect(screen.queryByRole('region', { name: 'Add a location' })).toBeNull();
    expect(list.queryByRole('button')).toBeNull();
  });

  it('does not offer the warehouse choice without ERP warehouse management', async () => {
    warehouses.listWarehouses.mockResolvedValue({ warehouses: [HAMRA_CAFE] });
    signInPosManager({ erp: ['erp:inventory:view'] });
    const user = userEvent.setup();
    renderPage();
    const list = await listRegion();
    await user.click(list.getByRole('button', { name: 'Edit [test] Harbour' }));
    expect(list.queryByLabelText('Stock comes from')).toBeNull();
    expect(warehouses.listWarehouses).not.toHaveBeenCalled();
  });

  it('offers the warehouse choice with ERP warehouse management and sends it', async () => {
    warehouses.listWarehouses.mockResolvedValue({ warehouses: [HAMRA_CAFE] });
    signInPosManager({ erp: ['erp:warehouses:manage'] });
    const user = userEvent.setup();
    renderPage();
    const list = await listRegion();
    await user.click(list.getByRole('button', { name: 'Edit [test] Harbour' }));
    const select = await list.findByLabelText('Stock comes from');
    await waitFor(() =>
      expect(within(select).getByRole('option', { name: '[test] Hamra Cafe' })).toBeTruthy()
    );
    await user.selectOptions(select, '21');
    await user.click(list.getByRole('button', { name: 'Save' }));
    await waitFor(() =>
      expect(client.updateLocation).toHaveBeenCalledWith({
        id: '12',
        body: expect.objectContaining({ warehouseId: '21' }),
      })
    );
  });
});

describe('Where POS sales at a location take stock from', () => {
  beforeEach(() => {
    warehouses.listWarehouses.mockResolvedValue({ warehouses: [HAMRA_CAFE, ROASTERY, CLOSED] });
    client.listLocations.mockResolvedValue({
      locations: [
        { ...DOWNTOWN, warehouseId: '0', stockWarehouseId: '22' },
        { ...HARBOUR, warehouseId: '0', stockWarehouseId: '0' },
      ],
    });
  });

  it('says which warehouse each location sells from, and warns when it is none', async () => {
    signIn({ isOwner: true });
    renderPage();
    const list = await listRegion();
    const rows = list.getAllByRole('listitem');
    expect(
      within(rows[0]).getByText('Stock from \u2068[test] Roastery\u2069 (automatic)')
    ).toBeTruthy();
    expect(
      within(rows[1]).getByText(
        'POS sales here are not taken from any warehouse. Edit the location and choose one.'
      )
    ).toBeTruthy();
  });

  it('lets the owner choose the warehouse and sends it with the edit', async () => {
    signIn({ isOwner: true });
    const user = userEvent.setup();
    renderPage();
    const list = await listRegion();
    await user.click(list.getByRole('button', { name: 'Edit [test] Harbour' }));
    const select = list.getByLabelText('Stock comes from');
    const options = within(select)
      .getAllByRole('option')
      .map((option) => option.textContent);
    // A closed warehouse is not offered.
    expect(options).toEqual([
      "Automatic: the warehouse with this location's name",
      '[test] Hamra Cafe',
      '[test] Roastery',
    ]);
    await user.selectOptions(select, '21');
    await user.click(list.getByRole('button', { name: 'Save' }));
    await waitFor(() =>
      expect(client.updateLocation).toHaveBeenCalledWith({
        id: '12',
        body: {
          name: '[test] Harbour',
          address: '',
          phone: '',
          warehouseId: '21',
          isActive: false,
        },
      })
    );
  });

  it('keeps a closed warehouse visible and explains a refused choice in Arabic', async () => {
    await initTestI18nFrom(locales, 'ar');
    client.listLocations.mockResolvedValue({
      locations: [{ ...DOWNTOWN, warehouseId: '23', stockWarehouseId: '0' }],
    });
    client.updateLocation.mockRejectedValue(refused(404, '{"message":"Warehouse not found"}'));
    signIn({ isAdmin: true });
    const user = userEvent.setup();
    renderPage();
    const list = within(await screen.findByRole('region', { name: 'مواقعك' }));
    await user.click(await list.findByRole('button', { name: 'تعديل [test] Downtown' }));
    const select = list.getByLabelText('المخزون من');
    expect(select).toHaveProperty('value', '23');
    expect(within(select).getByRole('option', { selected: true }).textContent).toBe(
      '\u2068[test] Closed\u2069 (غير نشط)'
    );
    await user.selectOptions(select, '21');
    await user.click(list.getByRole('button', { name: 'حفظ' }));
    expect((await list.findByRole('alert')).textContent).toBe(
      'اختر مستودعًا نشطًا لهذا النشاط التجاري.'
    );
  });

  it('shows the stored warehouse when the list arrives after the edit form opened', async () => {
    let arrive: (value: { warehouses: unknown[] }) => void = () => {};
    warehouses.listWarehouses.mockReturnValue(
      new Promise((resolve) => {
        arrive = resolve;
      })
    );
    client.listLocations.mockResolvedValue({
      locations: [{ ...DOWNTOWN, warehouseId: '21', stockWarehouseId: '21' }],
    });
    signIn({ isOwner: true });
    const user = userEvent.setup();
    renderPage();
    const list = await listRegion();
    await user.click(list.getByRole('button', { name: 'Edit [test] Downtown' }));
    expect(list.queryByLabelText('Stock comes from')).toBeNull();
    arrive({ warehouses: [HAMRA_CAFE, ROASTERY] });
    expect(await list.findByLabelText('Stock comes from')).toHaveProperty('value', '21');
  });

  it('leaves the warehouse out when deactivating, so the link stays', async () => {
    signIn({ isOwner: true });
    const user = userEvent.setup();
    renderPage();
    const list = await listRegion();
    await user.click(list.getByRole('button', { name: 'Reactivate [test] Harbour' }));
    await waitFor(() =>
      expect(client.updateLocation).toHaveBeenCalledWith({
        id: '12',
        body: { name: '[test] Harbour', address: '', phone: '', isActive: true },
      })
    );
  });
});
