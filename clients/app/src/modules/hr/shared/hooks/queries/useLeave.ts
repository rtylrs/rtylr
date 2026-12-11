import { createOneKitClient, getOneKitErrorMessage, unwrap } from '@voxire/api';
import { useMutation, useQuery, useQueryClient } from '@tanstack/react-query';
import { LeaveServiceClient } from '@voxire/voxie/hr/leave/v1/client';
import type {
  ListLeaveRequestsRequest,
  CreateLeaveRequestRequest,
  LeaveRequestPayload,
  LeaveTypePayload,
  LeaveBalancePayload,
  CreateLeaveTypeRequest,
  UpdateLeaveTypeBody,
} from '@voxire/voxie/hr/leave/v1/types';
import { hrTransport } from '../../lib/clients';
import { endOfMonth, startOfMonth } from '../../lib/hrDateUtils';
import { toast } from 'sonner';
import { useTranslation } from 'react-i18next';

const leaveClient = createOneKitClient(LeaveServiceClient, 'hr');

interface LeaveCalendarParams {
  month: number;
  year: number;
  departmentId?: number;
  locationId?: number;
}

interface LeaveCalendarResponse {
  requests: LeaveRequestPayload[];
}

export const useListLeaveTypes = () => {
  return useQuery<LeaveTypePayload[]>({
    queryKey: ['hr', 'leave-types'],
    queryFn: async (): Promise<LeaveTypePayload[]> => {
      const res = await leaveClient.listLeaveTypes({});
      return res.leaveTypes ?? [];
    },
  });
};

export const useCreateLeaveType = () => {
  const queryClient = useQueryClient();
  const { t } = useTranslation('hrCommon');

  return useMutation({
    mutationFn: (data: CreateLeaveTypeRequest) => leaveClient.createLeaveType(data),
    onSuccess: () => {
      queryClient.invalidateQueries({ queryKey: ['hr', 'leave-types'] });
      queryClient.invalidateQueries({ queryKey: ['hr', 'leave-balances'] });
      toast.success(t('hrLeave.policyCreated'));
    },
    onError: (error) => {
      toast.error(getOneKitErrorMessage(error, t('hrErrors.generic')));
    },
  });
};

export const useUpdateLeaveType = () => {
  const queryClient = useQueryClient();
  const { t } = useTranslation('hrCommon');

  return useMutation({
    mutationFn: ({ id, body }: { id: string; body: UpdateLeaveTypeBody }) =>
      leaveClient.updateLeaveType({ id, body }),
    onSuccess: () => {
      queryClient.invalidateQueries({ queryKey: ['hr', 'leave-types'] });
      queryClient.invalidateQueries({ queryKey: ['hr', 'leave-balances'] });
      toast.success(t('hrLeave.policies.updated'));
    },
    onError: (error) => {
      toast.error(getOneKitErrorMessage(error, t('hrErrors.generic')));
    },
  });
};

export const useListLeaveRequests = (
  params?: ListLeaveRequestsRequest,
  options?: { enabled?: boolean }
) => {
  return useQuery<LeaveRequestPayload[]>({
    queryKey: ['hr', 'leave-requests', params],
    enabled: options?.enabled ?? true,
    queryFn: async (): Promise<LeaveRequestPayload[]> => {
      const res = await leaveClient.listLeaveRequests(
        params ?? { employeeId: undefined, status: undefined }
      );
      return res.requests ?? [];
    },
  });
};

export const useCreateLeaveRequest = () => {
  const queryClient = useQueryClient();
  const { t } = useTranslation('hrCommon');

  return useMutation({
    mutationFn: (data: CreateLeaveRequestRequest) => leaveClient.createLeaveRequest(data),
    onSuccess: () => {
      queryClient.invalidateQueries({ queryKey: ['hr', 'leave-requests'] });
      queryClient.invalidateQueries({ queryKey: ['hr', 'leave-balances'] });
      toast.success(t('hrLeave.requestCreated'));
    },
    onError: (error) => {
      toast.error(getOneKitErrorMessage(error, t('hrErrors.generic')));
    },
  });
};

export type ApproveLeaveInput =
  | {
      requestId: string | number;
      body: { approved: true; rejectionReason?: never };
    }
  | {
      requestId: string | number;
      body: { approved: false; rejectionReason: string };
    };

export const useApproveLeave = () => {
  const queryClient = useQueryClient();
  const { t } = useTranslation('hrCommon');

  return useMutation({
    mutationFn: (data: ApproveLeaveInput) => {
      const rejectionReason =
        !data.body.approved && typeof data.body.rejectionReason === 'string'
          ? data.body.rejectionReason.trim()
          : '';
      if (!data.body.approved && !rejectionReason) {
        return Promise.reject(new Error('A rejection reason is required'));
      }

      return leaveClient.approveLeave({
        requestId: String(data.requestId),
        body: data.body.approved ? { approved: true } : { approved: false, rejectionReason },
      });
    },
    onSuccess: () => {
      queryClient.invalidateQueries({ queryKey: ['hr', 'leave-requests'] });
      queryClient.invalidateQueries({ queryKey: ['hr', 'leave-balances'] });
      queryClient.invalidateQueries({ queryKey: ['hr', 'leave-calendar'] });
      toast.success(t('hrLeave.requestUpdated'));
    },
    onError: (error) => {
      toast.error(getOneKitErrorMessage(error, t('hrErrors.generic')));
    },
  });
};

export const useListLeaveBalances = (employeeId?: string, year?: number) => {
  return useQuery<LeaveBalancePayload[]>({
    queryKey: ['hr', 'leave-balances', employeeId, year],
    enabled: !!employeeId,
    queryFn: async (): Promise<LeaveBalancePayload[]> => {
      const res = await leaveClient.listLeaveBalances({ employeeId, year });
      return res.balances ?? [];
    },
  });
};

export const useListAllLeaveBalances = (year?: number, options?: { enabled?: boolean }) => {
  return useQuery<LeaveBalancePayload[]>({
    queryKey: ['hr', 'leave-balances', 'all', year],
    enabled: options?.enabled ?? true,
    queryFn: async (): Promise<LeaveBalancePayload[]> => {
      const res = await leaveClient.listLeaveBalances({ year });
      return res.balances ?? [];
    },
  });
};

// No onekit contract exists for the leave calendar yet - stays on the legacy
// REST endpoint until hr_leave grows a matching rpc.
export const useGetLeaveCalendar = (params: LeaveCalendarParams) => {
  return useQuery<LeaveRequestPayload[]>({
    queryKey: ['hr', 'leave-calendar', params],
    queryFn: async (): Promise<LeaveRequestPayload[]> => {
      const monthStart = `${params.year}-${String(params.month).padStart(2, '0')}-01`;
      const res = await unwrap(
        hrTransport.get<LeaveCalendarResponse>('/hr/leave/calendar', {
          params: {
            dateFrom: startOfMonth(monthStart),
            dateTo: endOfMonth(monthStart),
            ...(params.locationId === undefined ? {} : { locationId: params.locationId }),
          },
        })
      );
      return (res as LeaveCalendarResponse).requests;
    },
  });
};
