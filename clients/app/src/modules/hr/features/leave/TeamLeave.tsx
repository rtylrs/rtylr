import React, { useMemo, useState } from 'react';
import { useTranslation } from 'react-i18next';
import { Clock, Wallet } from 'lucide-react';
import { EmptyState } from '@voxire/ui';
import type { LeaveBalancePayload } from '@voxire/voxie/hr/leave/v1/types';
import {
  useApproveLeave,
  useListAllLeaveBalances,
  useListLeaveRequests,
} from '../../shared/hooks/queries/useLeave';
import {
  Card,
  Pill,
  QueryError,
  SectionHeader,
  Select,
  Skeleton,
  Tabs,
} from '../../shared/components/ui';
import ApprovalButtons from '../../shared/components/ApprovalButtons';
import LeaveBalances from './LeaveBalances';
import { isHrRequestStatus, normalizeHrRequestStatus } from '../../shared/lib/requestStatus';

const STATUS_COLORS: Record<string, string> = {
  pending: 'var(--hr-status-submitted)',
  approved: 'var(--hr-status-approved)',
  rejected: 'var(--hr-status-rejected)',
};

const FILTER_STATUSES = ['All', 'Pending', 'Approved', 'Rejected'] as const;

interface EmployeeOption {
  id: string;
  name: string;
}

interface TeamLeaveProps {
  initialStatus?: (typeof FILTER_STATUSES)[number];
  employeeNamesById: Map<string, string>;
  employeeOptions: EmployeeOption[];
  leaveTypesById: Map<string, string>;
  myEmployeeId?: number;
}

const TeamLeave = ({
  initialStatus = 'All',
  employeeNamesById,
  employeeOptions,
  leaveTypesById,
  myEmployeeId,
}: TeamLeaveProps): React.JSX.Element => {
  const { t } = useTranslation('hrCommon');
  const currentYear = new Date().getFullYear();
  const [selectedEmployeeId, setSelectedEmployeeId] = useState('');
  const [selectedYear, setSelectedYear] = useState(currentYear);
  const [statusFilter, setStatusFilter] = useState(initialStatus);

  const {
    data: allBalances,
    isLoading: balancesLoading,
    isError: balancesError,
    isFetching: balancesFetching,
    refetch: refetchBalances,
  } = useListAllLeaveBalances(selectedYear, { enabled: !selectedEmployeeId });

  const {
    data: requests,
    isLoading: requestsLoading,
    isError: requestsError,
    isFetching: requestsFetching,
    refetch: refetchRequests,
  } = useListLeaveRequests({
    limit: 100,
    employeeId: selectedEmployeeId || undefined,
    status: statusFilter === 'Pending' ? 'pending' : undefined,
  });

  const approveLeave = useApproveLeave();

  // The server sends each request's employee name; the employee list is only a fallback.
  const formatEmployeeName = (employeeId?: string, employeeName?: string): string =>
    employeeName ||
    (employeeId ? employeeNamesById.get(String(employeeId)) : undefined) ||
    t('hrLeave.employee');

  const mergedEmployeeOptions = useMemo(() => {
    const map = new Map<string, string>();
    employeeOptions.forEach((opt) => map.set(opt.id, opt.name));
    (allBalances ?? []).forEach((b) => {
      if (b.employeeId && !map.has(String(b.employeeId))) {
        map.set(String(b.employeeId), `${t('hrLeave.employee')} #${b.employeeId}`);
      }
    });
    (requests ?? []).forEach((r) => {
      if (r.employeeId && !map.has(String(r.employeeId))) {
        map.set(String(r.employeeId), `${t('hrLeave.employee')} #${r.employeeId}`);
      }
    });
    return Array.from(map.entries())
      .map(([id, name]) => ({ id, name }))
      .sort((a, b) => a.name.localeCompare(b.name));
  }, [employeeOptions, allBalances, requests, t]);

  const groupedBalances = useMemo(() => {
    const groups = new Map<string, LeaveBalancePayload[]>();
    (allBalances ?? []).forEach((balance) => {
      const empId = String(balance.employeeId ?? '');
      if (!empId) return;
      const list = groups.get(empId) ?? [];
      list.push(balance);
      groups.set(empId, list);
    });
    return Array.from(groups.entries())
      .map(([employeeId, balances]) => ({
        employeeId,
        name:
          balances.find((balance) => balance.employeeName)?.employeeName ||
          employeeNamesById.get(employeeId) ||
          t('hrLeave.employee'),
        balances,
      }))
      .sort((a, b) => a.name.localeCompare(b.name));
  }, [allBalances, employeeNamesById, t]);

  const filteredRequests = (requests ?? []).filter((r) =>
    statusFilter === 'All' ? true : isHrRequestStatus(r.status, statusFilter)
  );

  const yearOptions = [currentYear, currentYear + 1];

  return (
    <div style={{ display: 'flex', flexDirection: 'column', gap: 20 }}>
      <div style={{ display: 'flex', gap: 12, flexWrap: 'wrap', alignItems: 'center' }}>
        <Select
          aria-label={t('hrLeave.team.filterByEmployee')}
          value={selectedEmployeeId}
          onChange={(e) => setSelectedEmployeeId(e.target.value)}
          style={{ width: 'auto', minWidth: 220 }}
        >
          <option value="">{t('hrLeave.team.allEmployees')}</option>
          {mergedEmployeeOptions.map((emp) => (
            <option key={emp.id} value={emp.id}>
              {emp.name}
            </option>
          ))}
        </Select>

        <Select
          aria-label={t('hrLeave.team.year')}
          value={String(selectedYear)}
          onChange={(e) => setSelectedYear(Number(e.target.value))}
          style={{ width: 'auto', minWidth: 110 }}
        >
          {yearOptions.map((yr) => (
            <option key={yr} value={yr}>
              {yr}
            </option>
          ))}
        </Select>
      </div>

      <div style={{ display: 'flex', flexDirection: 'column', gap: 12 }}>
        <SectionHeader title={t('hrLeave.team.balancesTitle')} />

        {selectedEmployeeId ? (
          <LeaveBalances employeeId={selectedEmployeeId} year={selectedYear} />
        ) : balancesError ? (
          <QueryError onRetry={() => refetchBalances()} isRetrying={balancesFetching} />
        ) : balancesLoading ? (
          <div style={{ display: 'flex', flexDirection: 'column', gap: 8 }}>
            {[1, 2].map((i) => (
              <Skeleton key={i} height={96} />
            ))}
          </div>
        ) : groupedBalances.length === 0 ? (
          <EmptyState
            icon={Wallet}
            title={t('hrLeave.team.emptyBalances')}
            description={t('hrLeave.team.emptyBalancesDescription')}
            action={{ label: t('hrCommon.refresh'), onClick: () => refetchBalances() }}
          />
        ) : (
          <div style={{ display: 'flex', flexDirection: 'column', gap: 10 }}>
            {groupedBalances.map((group) => (
              <Card key={group.employeeId}>
                <div
                  style={{
                    fontSize: 13,
                    fontWeight: 700,
                    color: 'var(--hr-text)',
                    marginBottom: 10,
                  }}
                >
                  {group.name}
                </div>
                <div
                  style={{
                    display: 'grid',
                    gridTemplateColumns: 'repeat(auto-fill, minmax(180px, 1fr))',
                    gap: 10,
                  }}
                >
                  {group.balances.map((balance) => {
                    const typeName =
                      leaveTypesById.get(String(balance.leaveTypeId)) ?? `#${balance.leaveTypeId}`;
                    return (
                      <div
                        key={`${group.employeeId}-${balance.leaveTypeId}`}
                        style={{
                          padding: 10,
                          borderRadius: 8,
                          background: 'var(--hr-hover)',
                          display: 'flex',
                          flexDirection: 'column',
                          gap: 4,
                        }}
                      >
                        <div
                          style={{
                            fontSize: 11,
                            fontWeight: 600,
                            color: 'var(--hr-text-muted)',
                          }}
                        >
                          {typeName}
                        </div>
                        <div style={{ fontSize: 16, fontWeight: 700, color: 'var(--hr-text)' }}>
                          {balance.remainingDays ?? 0}
                          <span
                            style={{
                              fontSize: 11,
                              fontWeight: 500,
                              color: 'var(--hr-text-muted)',
                              marginInlineStart: 4,
                            }}
                          >
                            {t('hrLeave.balances.daysLeft')}
                          </span>
                        </div>
                        <div style={{ fontSize: 10, color: 'var(--hr-text-dim)' }}>
                          {t('hrLeave.balances.entitled')}: {balance.entitledDays ?? 0} ·{' '}
                          {t('hrLeave.balances.used')}: {balance.usedDays ?? 0} ·{' '}
                          {t('hrLeave.balances.pending')}: {balance.pendingDays ?? 0}
                        </div>
                      </div>
                    );
                  })}
                </div>
              </Card>
            ))}
          </div>
        )}
      </div>

      <div style={{ display: 'flex', flexDirection: 'column', gap: 12 }}>
        <SectionHeader title={t('hrLeave.team.requestsTitle')} />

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

        {requestsError ? (
          <QueryError onRetry={() => refetchRequests()} isRetrying={requestsFetching} />
        ) : requestsLoading ? (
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
              statusFilter !== 'All' || selectedEmployeeId
                ? {
                    label: t('hrCommon.clearFilters'),
                    onClick: () => {
                      setStatusFilter('All');
                      setSelectedEmployeeId('');
                    },
                  }
                : undefined
            }
          />
        ) : (
          <div style={{ display: 'flex', flexDirection: 'column', gap: 8 }}>
            {filteredRequests.map((req) => (
              <Card key={req.id} style={{ display: 'flex', alignItems: 'center', gap: 16 }}>
                <div style={{ flex: 1, minWidth: 0 }}>
                  <div style={{ display: 'flex', alignItems: 'center', gap: 8, flexWrap: 'wrap' }}>
                    <span style={{ fontSize: 13, fontWeight: 700, color: 'var(--hr-text)' }}>
                      {formatEmployeeName(req.employeeId, req.employeeName)}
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
                {isHrRequestStatus(req.status, 'pending') &&
                  (myEmployeeId === undefined ||
                    String(req.employeeId) !== String(myEmployeeId)) && (
                    <ApprovalButtons
                      allowNote
                      rejectNoteRequired
                      onApprove={() => {
                        if (req.id) {
                          approveLeave.mutate({
                            requestId: req.id,
                            body: { approved: true },
                          });
                        }
                      }}
                      onReject={(reason) => {
                        if (req.id && reason?.trim()) {
                          approveLeave.mutate({
                            requestId: req.id,
                            body: { approved: false, rejectionReason: reason.trim() },
                          });
                        }
                      }}
                    />
                  )}
              </Card>
            ))}
          </div>
        )}
      </div>
    </div>
  );
};

export default TeamLeave;
