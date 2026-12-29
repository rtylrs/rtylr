import React, { useMemo, useState } from 'react';
import { pageTitle } from '../../shared/lib/pageTitle';
import { Link, useLocation, useNavigate } from '@tanstack/react-router';
import { useTranslation } from 'react-i18next';
import { HelmetContainer } from '@voxire/components';
import { Plus, Clock } from 'lucide-react';
import { EmptyState } from '@voxire/ui';
import { useListLeaveRequests, useListLeaveTypes } from '../../shared/hooks/queries/useLeave';
import { useListEmployees } from '../../shared/hooks/queries/useEmployees';
import { useStaff } from '../staff/useStaff';
import { useMyEmployeeId } from '../../shared/hooks/useHrExtras';
import {
  Card,
  SectionHeader,
  Button,
  Skeleton,
  QueryError,
  Tabs,
  Pill,
} from '../../shared/components/ui';
import LeaveBalances from './LeaveBalances';
import TeamLeave from './TeamLeave';
import { canHrPermission } from '../../shared/lib/hrPermissions';
import { isHrRequestStatus, normalizeHrRequestStatus } from '../../shared/lib/requestStatus';

const STATUS_COLORS: Record<string, string> = {
  pending: 'var(--hr-status-submitted)',
  approved: 'var(--hr-status-approved)',
  rejected: 'var(--hr-status-rejected)',
};

type TabKey = 'myLeave' | 'teamLeave' | 'teamCalendar';

const FILTER_STATUSES = ['All', 'Pending', 'Approved', 'Rejected'] as const;

const LeaveCalendarLazy = React.lazy(() => import('./LeaveCalendar'));

const Leave = (): React.JSX.Element => {
  const { t } = useTranslation('hrCommon');
  const navigate = useNavigate();
  const canApprove = canHrPermission('hr:time_off:approve');
  const hash = useLocation({ select: (location) => location.hash });
  const showPending = canApprove && hash === 'pending-approvals';
  const [tab, setTab] = useState<TabKey>(showPending ? 'teamLeave' : 'myLeave');
  const [statusFilter, setStatusFilter] = useState<(typeof FILTER_STATUSES)[number]>('All');
  const canViewEmployees = canHrPermission('hr:employees:view');
  const { data: staff } = useStaff({ enabled: canApprove && canViewEmployees });
  const { data: myEmployeeId } = useMyEmployeeId();
  const { data: leaveTypes } = useListLeaveTypes();
  const { data: employeesData } = useListEmployees(
    { limit: 100, offset: 0 },
    { enabled: canApprove && canViewEmployees }
  );

  // When an approver views "My Leave", filter to their own employee row so
  // team requests stay on the dedicated Team Leave tab instead of mixing in.
  const myRequestsParams =
    canApprove && myEmployeeId !== undefined
      ? { employeeId: String(myEmployeeId), limit: 100, status: undefined }
      : undefined;
  const {
    data: requests,
    isLoading,
    isError,
    isFetching,
    refetch,
  } = useListLeaveRequests(myRequestsParams, {
    enabled: !canApprove || myEmployeeId !== undefined,
  });

  const tabKeys: readonly TabKey[] = useMemo(
    () => (canApprove ? ['myLeave', 'teamLeave', 'teamCalendar'] : ['myLeave', 'teamCalendar']),
    [canApprove]
  );

  const leaveTypesById = useMemo(() => {
    const map = new Map<string, string>();
    (leaveTypes ?? []).forEach((lt) => {
      if (lt.id && lt.name) {
        map.set(String(lt.id), lt.name);
      }
    });
    return map;
  }, [leaveTypes]);

  const { employeeNamesById, employeeOptions } = useMemo(() => {
    const map = new Map<string, string>();
    const options: Array<{ id: string; name: string }> = [];
    if (!canViewEmployees) return { employeeNamesById: map, employeeOptions: options };
    // As on the staff profile, staff IDs and leave employee IDs are distinct.
    const byEmail = new Map<string, string>();
    for (const emp of employeesData?.employees ?? []) {
      const email = emp.email?.trim().toLowerCase();
      if (email && emp.id && !byEmail.has(email)) byEmail.set(email, String(emp.id));
    }
    for (const member of staff ?? []) {
      const id = byEmail.get(member.email.trim().toLowerCase());
      if (!id || map.has(id)) continue;
      map.set(id, member.name);
      options.push({ id, name: member.name });
    }
    options.sort((a, b) => a.name.localeCompare(b.name));
    return { employeeNamesById: map, employeeOptions: options };
  }, [canViewEmployees, employeesData, staff]);

  const filteredRequests = (requests ?? []).filter((r) =>
    statusFilter === 'All' ? true : isHrRequestStatus(r.status, statusFilter)
  );

  const tabLabels = tabKeys.map((key) => t(`hrLeave.tabs.${key}`));

  return (
    <>
      <HelmetContainer title={pageTitle(t('hrNav.leave'))} />
      <div style={{ display: 'flex', flexDirection: 'column', gap: 20 }}>
        <SectionHeader
          guide="hr.leave"
          title={t('hrLeave.title')}
          subtitle={t('hrLeave.subtitle')}
          right={
            <Link to="/hr/leave/new" style={{ textDecoration: 'none' }}>
              <Button variant="primary" icon={<Plus size={13} />}>
                {t('hrLeave.newRequest')}
              </Button>
            </Link>
          }
        />

        <Tabs
          tabs={tabLabels}
          active={t(`hrLeave.tabs.${tab}`)}
          onChange={(label) => {
            const idx = tabLabels.indexOf(label);
            if (idx >= 0) setTab(tabKeys[idx]);
          }}
        />

        {tab === 'myLeave' && (
          <>
            <LeaveBalances />

            <Tabs
              tabs={FILTER_STATUSES.map((s) => t(`hrLeave.statuses.${s.toLowerCase()}`))}
              active={t(`hrLeave.statuses.${statusFilter.toLowerCase()}`)}
              onChange={(label) => {
                const idx = FILTER_STATUSES.findIndex(
                  (s) => t(`hrLeave.statuses.${s.toLowerCase()}`) === label
                );
                if (idx >= 0) setStatusFilter(FILTER_STATUSES[idx]);
              }}
            />

            {isError ? (
              <QueryError onRetry={() => refetch()} isRetrying={isFetching} />
            ) : isLoading ? (
              <div style={{ display: 'flex', flexDirection: 'column', gap: 8 }}>
                {[1, 2, 3].map((i) => (
                  <Skeleton key={i} height={72} />
                ))}
              </div>
            ) : filteredRequests.length === 0 ? (
              <EmptyState
                icon={Clock}
                title={t('hrLeave.emptyTitle')}
                description={t('hrLeave.emptyDescription')}
                action={
                  statusFilter !== 'All'
                    ? { label: t('hrCommon.clearFilters'), onClick: () => setStatusFilter('All') }
                    : {
                        label: t('hrLeave.newRequest'),
                        onClick: () => navigate({ to: '/hr/leave/new' }),
                      }
                }
              />
            ) : (
              <div style={{ display: 'flex', flexDirection: 'column', gap: 8 }}>
                {filteredRequests.map((req) => (
                  <Card key={req.id} style={{ display: 'flex', alignItems: 'center', gap: 16 }}>
                    <div style={{ flex: 1, minWidth: 0 }}>
                      <div
                        style={{ display: 'flex', alignItems: 'center', gap: 8, flexWrap: 'wrap' }}
                      >
                        <span style={{ fontSize: 13, fontWeight: 700, color: 'var(--hr-text)' }}>
                          {req.employeeName ||
                            employeeNamesById.get(String(req.employeeId)) ||
                            t('hrLeave.employee')}
                        </span>
                        <Pill color={STATUS_COLORS[normalizeHrRequestStatus(req.status)]}>
                          {t(`hrLeave.statuses.${(req.status ?? '').toLowerCase()}`, {
                            defaultValue: req.status || '—',
                          })}
                        </Pill>
                        <span style={{ fontSize: 10, color: 'var(--hr-text-dim)' }}>
                          {leaveTypesById.get(String(req.leaveTypeId)) ?? `#${req.leaveTypeId}`}
                        </span>
                      </div>
                      <div style={{ fontSize: 11, color: 'var(--hr-text-muted)', marginTop: 3 }}>
                        {req.startDate}, {req.endDate} · {req.totalDays} {t('hrLeave.days')}
                      </div>
                      {req.notes && (
                        <div style={{ fontSize: 10, color: 'var(--hr-text-dim)', marginTop: 2 }}>
                          {req.notes}
                        </div>
                      )}
                    </div>
                  </Card>
                ))}
              </div>
            )}
          </>
        )}

        {tab === 'teamLeave' && canApprove && (
          <TeamLeave
            initialStatus={showPending ? 'Pending' : 'All'}
            employeeNamesById={employeeNamesById}
            employeeOptions={employeeOptions}
            leaveTypesById={leaveTypesById}
            myEmployeeId={myEmployeeId}
          />
        )}

        {tab === 'teamCalendar' && (
          <React.Suspense fallback={<Skeleton height={400} />}>
            <LeaveCalendarLazy />
          </React.Suspense>
        )}
      </div>
    </>
  );
};

export default Leave;
