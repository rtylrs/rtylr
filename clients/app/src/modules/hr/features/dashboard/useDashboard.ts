import { createOneKitClient } from '@voxire/api';
import { useQuery, useMutation, useQueryClient } from '@tanstack/react-query';
import { DashboardServiceClient } from '@voxire/voxie/hr/dashboard/v1/client';
import type { DashboardWidgetPayload } from '@voxire/voxie/hr/dashboard/v1/types';
import { hrDashboardStatsSchema, getDashboardResponseSchema } from '../../shared/schemas/dashboard';
import type { DashboardWidget } from '../../shared/schemas/dashboard';

const dashboardClient = createOneKitClient(DashboardServiceClient, 'hr');

function toWidgetPayload(w: DashboardWidget): DashboardWidgetPayload {
  return {
    id: String(w.id),
    ownerId: String(w.ownerId),
    roleId: String(w.roleId),
    widgetType: w.widgetType,
    positionX: w.positionX,
    positionY: w.positionY,
    width: w.width,
    height: w.height,
    ...(typeof w.config === 'string' ? { config: w.config } : {}),
  };
}

export function useHRDashboard() {
  return useQuery({
    queryKey: ['hr', 'hr-dashboard'],
    queryFn: async () => {
      const res = await dashboardClient.getHRDashboard({});
      const stats = res.stats;
      return hrDashboardStatsSchema.parse({
        totalStaff: stats?.totalStaff ?? 0,
        onShiftToday: stats?.onShiftToday ?? 0,
        openPositions: 0,
        monthlyPayroll: 0,
        recentActivity: [],
        todayAtGlance: {
          shiftsScheduled: stats?.onShiftToday ?? 0,
          newApplications: 0,
          pendingApprovals: stats?.pendingTimeOff ?? 0,
        },
      });
    },
  });
}

export function useGetDashboard() {
  return useQuery({
    queryKey: ['hr', 'hr-dashboard-widgets'],
    queryFn: async () => {
      const res = await dashboardClient.getDashboardWidgets({});
      return getDashboardResponseSchema.parse({
        widgets: res.widgets ?? [],
        data: res.data ?? {},
      });
    },
    staleTime: 1000 * 60,
  });
}

export function useUpdateWidgetLayout(): ReturnType<
  typeof useMutation<{ success: boolean }, Error, DashboardWidget[]>
> {
  const qc = useQueryClient();
  return useMutation({
    mutationFn: async (widgets: DashboardWidget[]) => {
      const res = await dashboardClient.updateDashboardWidgets({
        widgets: widgets.map(toWidgetPayload),
      });
      return { success: res.success ?? false };
    },
    onSuccess: () => {
      qc.invalidateQueries({ queryKey: ['hr', 'hr-dashboard'] });
      qc.invalidateQueries({ queryKey: ['hr', 'hr-dashboard-widgets'] });
    },
  });
}
