import { beforeEach, describe, expect, it, vi } from 'vitest';

const { listAudit, listRegisterStaff } = vi.hoisted(() => ({
  listAudit: vi.fn(),
  listRegisterStaff: vi.fn(),
}));

vi.mock('@voxire/api', () => ({
  createOneKitClient: (Client: { name: string }) =>
    Client.name === 'AuditServiceClient' ? { listAudit } : { listRegisterStaff },
}));

import { fetchHistoryPage, fetchLocationStaff, localDayRange, toHistoryPage } from './historyApi';
import { OPERATOR_TOKEN_HEADER } from '../../shared/services/api/operatorToken';

describe('localDayRange', () => {
  it('covers the till’s own calendar day, midnight to midnight', () => {
    const { from, to } = localDayRange('2026-12-14');
    const start = new Date(from);
    const end = new Date(to);
    expect([
      start.getFullYear(),
      start.getMonth(),
      start.getDate(),
      start.getHours(),
      start.getMinutes(),
    ]).toEqual([2026, 11, 14, 0, 0]);
    expect([end.getMonth(), end.getDate(), end.getHours()]).toEqual([11, 15, 0]);
  });

  it('rolls over the end of a month and a year', () => {
    const end = new Date(localDayRange('2026-12-31').to);
    expect([end.getFullYear(), end.getMonth(), end.getDate()]).toEqual([2027, 0, 1]);
  });
});

describe('fetchHistoryPage', () => {
  beforeEach(() => {
    listAudit.mockReset();
    listAudit.mockResolvedValue({ logs: [], scope: 'own' });
  });

  it('sends the PIN employee token in its header and the filters as ids', async () => {
    await fetchHistoryPage({
      locationId: 3,
      day: '2026-12-14',
      terminalId: 7,
      employeeId: '42',
      group: 'register',
      cursor: 'next',
      operatorToken: 'pin-token',
    });
    const [request, options] = listAudit.mock.calls[0];
    expect(request).toMatchObject({
      locationId: '3',
      terminalId: '7',
      employeeId: '42',
      group: 'register',
      cursor: 'next',
    });
    expect(options).toEqual({
      headers: { [OPERATOR_TOKEN_HEADER]: 'pin-token' },
    });
  });

  it('asks for every register and sends no header without a PIN sign-in', async () => {
    await fetchHistoryPage({
      locationId: 3,
      day: '2026-12-14',
      terminalId: null,
      operatorToken: null,
    });
    const [request, options] = listAudit.mock.calls[0];
    expect(request.terminalId).toBeUndefined();
    expect(request.group).toBeUndefined();
    expect(options).toEqual({ headers: undefined });
  });
});

describe('toHistoryPage', () => {
  it('reads states, drops incomplete lines and treats an unknown scope as own', () => {
    const page = toHistoryPage({
      scope: 'everything',
      nextCursor: '',
      logs: [
        {
          id: '1',
          action: 'register.entry.recorded',
          createdAt: '2026-12-14T08:00:00Z',
          afterState: '{"amount":"5.00"}',
          beforeState: 'not json',
        },
        { id: '2', createdAt: '2026-12-14T08:00:00Z' },
        {
          id: '3',
          action: 'people.pin.signed_in',
          createdAt: '2026-12-14T09:00:00Z',
          afterState: '[1,2]',
          employeeName: '  ',
        },
      ],
    });
    expect(page.scope).toBe('own');
    expect(page.nextCursor).toBeNull();
    expect(page.lines.map((line) => line.id)).toEqual(['1', '3']);
    expect(page.lines[0].after).toEqual({ amount: '5.00' });
    expect(page.lines[0].before).toBeNull();
    expect(page.lines[1].after).toBeNull();
    expect(page.lines[1].employeeName).toBeNull();
  });
});

describe('fetchLocationStaff', () => {
  it('keeps only named people and carries the PIN token', async () => {
    listRegisterStaff.mockResolvedValue({
      staff: [{ userId: '9', name: ' Rania ' }, { userId: '10' }],
    });
    await expect(fetchLocationStaff(3, 'tok')).resolves.toEqual([{ userId: '9', name: 'Rania' }]);
    expect(listRegisterStaff.mock.calls[0][1]).toEqual({
      headers: { [OPERATOR_TOKEN_HEADER]: 'tok' },
    });
  });

  it('reads every page of a long staff list', async () => {
    listRegisterStaff.mockReset();
    listRegisterStaff
      .mockResolvedValueOnce({ staff: [{ userId: '9', name: 'Rania' }], hasMore: true })
      .mockResolvedValueOnce({ staff: [{ userId: '10', name: 'Sam' }], hasMore: false });
    const members = await fetchLocationStaff(3);
    expect(members.map((member) => member.name)).toEqual(['Rania', 'Sam']);
    expect(listRegisterStaff.mock.calls.map(([request]) => request.page)).toEqual([1, 2]);
  });
});
