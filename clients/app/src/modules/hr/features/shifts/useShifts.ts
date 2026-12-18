import { unwrap } from '@voxire/api';
import { useTranslation } from 'react-i18next';
import { useMemo } from 'react';
import { useQuery, useMutation, useQueryClient } from '@tanstack/react-query';
import { toast } from 'sonner';
import { hrApi, CreateShiftInput } from '../../shared/services/hrApi';
import { hrExtras } from '../../shared/services/hrExtras';
import { useStaff } from '../staff/useStaff';

const shiftStatuses = {
  scheduled: { status: 'Scheduled', statusKey: 'hrShifts.statuses.scheduled' },
  in_progress: { status: 'In Progress', statusKey: 'hrShifts.statuses.inProgress' },
  completed: { status: 'Completed', statusKey: 'hrShifts.statuses.completed' },
  absent: { status: 'Absent', statusKey: 'hrAttendance.statuses.absent' },
  cancelled: { status: 'Cancelled', statusKey: 'hrLeave.statuses.cancelled' },
} as const;

export function useShifts(days: string[]) {
  const { t } = useTranslation('hrCommon');
  const schedule = useQuery({
    queryKey: ['hr', 'schedule', days],
    queryFn: async () => (await Promise.all(days.map(hrExtras.listDayShifts))).flat(),
  });
  const staffQuery = useStaff();
  const staff = staffQuery.isSuccess ? staffQuery.data : undefined;
  const shifts = useMemo(() => {
    const staffById = new Map(staff?.map((member) => [member.id, member]));
    return (schedule.data ?? []).map((row) => {
      const member = staffById.get(row.staffId);
      return {
        id: row.id,
        staffId: row.staffId,
        staffName: member?.name ?? t('hrTimesheets.approvals.employeeId', { id: row.staffId }),
        role: member?.role ?? '',
        day: row.date,
        start: row.startTime,
        end: row.endTime,
        color: row.color || undefined,
        ...shiftStatuses[row.status],
      };
    });
  }, [schedule.data, staff, t]);
  return { schedule, shifts, staffQuery, staff };
}

export function useCreateShift() {
  const { t } = useTranslation('hrCommon');
  const qc = useQueryClient();
  return useMutation({
    mutationFn: (data: CreateShiftInput) => unwrap(hrApi.createShift(data)),
    onSuccess: () =>
      Promise.all([
        qc.invalidateQueries({ queryKey: ['hr', 'schedule'] }),
        qc.invalidateQueries({ queryKey: ['hr', 'shifts'] }),
      ]),
    onError: () => toast.error(t('hrErrors.createShift')),
  });
}
