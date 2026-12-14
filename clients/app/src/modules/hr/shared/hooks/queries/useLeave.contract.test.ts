import { describe, expect, it, vi } from 'vitest';
import { LeaveServiceClient } from '@voxire/voxie/hr/leave/v1/client';

describe('LeaveServiceClient leave policy validation', () => {
  it('accepts 0 carry-over days and 0 notice days when creating a leave policy', async () => {
    const fetchMock = vi.fn().mockResolvedValue(
      new Response(
        JSON.stringify({
          leave_type: {
            id: '1',
            name: 'Sick Leave',
            is_paid: true,
            requires_approval: true,
            accrual_rule: 'annual',
            accrual_amount: 10,
            max_carryover_days: 0,
            min_notice_days: 0,
            is_active: true,
          },
        }),
        { status: 200, headers: { 'Content-Type': 'application/json' } }
      )
    );

    const client = new LeaveServiceClient('https://api.example.test', { fetch: fetchMock });
    const res = await client.createLeaveType({
      name: 'Sick Leave',
      isPaid: true,
      requiresApproval: true,
      accrualRule: 'annual',
      accrualAmount: 10,
      maxCarryoverDays: 0,
      minNoticeDays: 0,
    });

    expect(fetchMock).toHaveBeenCalledTimes(1);
    expect(res.leaveType?.maxCarryoverDays).toBe(0);
    expect(res.leaveType?.minNoticeDays).toBe(0);
  });

  it('accepts 0 and rejects negative limits when updating a leave policy', async () => {
    const fetchMock = vi.fn().mockResolvedValue(
      new Response(
        JSON.stringify({
          leave_type: {
            id: '10',
            name: 'Annual Leave',
            max_carryover_days: 0,
            min_notice_days: 0,
            is_active: true,
          },
        }),
        { status: 200, headers: { 'Content-Type': 'application/json' } }
      )
    );

    const client = new LeaveServiceClient('https://api.example.test', { fetch: fetchMock });
    const res = await client.updateLeaveType({
      id: '10',
      body: { maxCarryoverDays: 0, minNoticeDays: 0 },
    });

    expect(fetchMock).toHaveBeenCalledTimes(1);
    expect(res.leaveType?.maxCarryoverDays).toBe(0);

    await expect(
      client.updateLeaveType({ id: '10', body: { maxCarryoverDays: -1 } })
    ).rejects.toThrow(/max_carryover_days/);
  });
});
