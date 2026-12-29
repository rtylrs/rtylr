import { GuideBeside } from '../../../../shared/components/GuideBeside';
import React, { useMemo } from 'react';
import { useTranslation } from 'react-i18next';
import { Wallet } from 'lucide-react';
import { EmptyState } from '@voxire/ui';
import { useListLeaveBalances, useListLeaveTypes } from '../../shared/hooks/queries/useLeave';
import { useMyEmployeeId } from '../../shared/hooks/useHrExtras';
import { Card, QueryError, Skeleton } from '../../shared/components/ui';
import { isEmployeeProfileMissingError } from '../../shared/lib/employeeProfile';

interface LeaveBalancesProps {
  employeeId?: string;
  year?: number;
}

const LeaveBalances = ({
  employeeId: explicitEmployeeId,
  year,
}: LeaveBalancesProps = {}): React.JSX.Element => {
  const { t } = useTranslation('hrCommon');
  const {
    data: myEmployeeId,
    isLoading: isEmployeeLoading,
    error: employeeError,
    isFetching: isEmployeeFetching,
    refetch: refetchEmployee,
  } = useMyEmployeeId({ enabled: explicitEmployeeId === undefined });
  const employeeId =
    explicitEmployeeId ?? (myEmployeeId !== undefined ? String(myEmployeeId) : undefined);
  const {
    data: balances,
    isLoading,
    isError,
    isFetching,
    refetch,
  } = useListLeaveBalances(employeeId, year);
  const { data: leaveTypes } = useListLeaveTypes();

  const leaveTypesById = useMemo(() => {
    const map = new Map<string, string>();
    (leaveTypes ?? []).forEach((lt) => {
      if (lt.name) {
        map.set(String(lt.id), lt.name);
      }
    });
    return map;
  }, [leaveTypes]);

  if (employeeError && !isEmployeeProfileMissingError(employeeError)) {
    return <QueryError onRetry={() => refetchEmployee()} isRetrying={isEmployeeFetching} />;
  }

  if (isError) {
    return <QueryError onRetry={() => refetch()} isRetrying={isFetching} />;
  }

  if (isLoading || isEmployeeLoading) {
    return (
      <div
        style={{
          display: 'grid',
          gridTemplateColumns: 'repeat(auto-fill, minmax(200px, 1fr))',
          gap: 12,
        }}
      >
        {[1, 2, 3].map((i) => (
          <Skeleton key={i} height={120} />
        ))}
      </div>
    );
  }

  // Without an employee the server would answer with everybody's balances.
  if (employeeId === undefined) {
    return (
      <EmptyState
        icon={Wallet}
        title={t('hrAttendance.noEmployeeProfileTitle')}
        description={t('hrLeave.balances.noEmployeeProfile')}
      />
    );
  }

  if (!balances || balances.length === 0) {
    return (
      <EmptyState
        icon={Wallet}
        title={t('hrLeave.balances.emptyTitle')}
        description={t('hrLeave.balances.emptyDescription')}
        action={{ label: t('hrCommon.refresh'), onClick: () => refetch() }}
      />
    );
  }

  return (
    <div
      style={{
        display: 'grid',
        gridTemplateColumns: 'repeat(auto-fill, minmax(200px, 1fr))',
        gap: 12,
      }}
    >
      {balances.map((balance, index) => {
        const typeName =
          leaveTypesById.get(String(balance.leaveTypeId)) || `#${balance.leaveTypeId}`;
        return (
          <Card key={balance.leaveTypeId}>
            <GuideBeside
              guide="hr.leave.balance"
              enabled={index === 0}
              className="gap-4 pe-5 min-h-11"
            >
              <div
                style={{
                  fontSize: 12,
                  fontWeight: 600,
                  color: 'var(--hr-text-muted)',
                  marginBottom: 8,
                  textTransform: 'uppercase',
                  letterSpacing: '0.05em',
                }}
              >
                {typeName}
              </div>
            </GuideBeside>
            <div
              style={{ fontSize: 28, fontWeight: 700, color: 'var(--hr-text)', marginBottom: 12 }}
            >
              {balance.remainingDays ?? 0}
              <span
                style={{
                  fontSize: 12,
                  fontWeight: 500,
                  color: 'var(--hr-text-muted)',
                  marginInlineStart: 4,
                }}
              >
                {t('hrLeave.balances.daysLeft')}
              </span>
            </div>
            <div style={{ display: 'flex', flexDirection: 'column', gap: 4 }}>
              <BalanceRow
                label={t('hrLeave.balances.entitled')}
                value={balance.entitledDays ?? 0}
                color="var(--hr-accent)"
              />
              <BalanceRow
                label={t('hrLeave.balances.used')}
                value={balance.usedDays ?? 0}
                color="var(--hr-status-rejected)"
              />
              <BalanceRow
                label={t('hrLeave.balances.pending')}
                value={balance.pendingDays ?? 0}
                color="var(--hr-status-submitted)"
              />
            </div>
          </Card>
        );
      })}
    </div>
  );
};

const BalanceRow = ({
  label,
  value,
  color,
}: {
  label: string;
  value: number;
  color: string;
}): React.JSX.Element => (
  <div
    style={{ display: 'flex', justifyContent: 'space-between', alignItems: 'center', fontSize: 11 }}
  >
    <span style={{ color: 'var(--hr-text-muted)' }}>{label}</span>
    <span style={{ fontWeight: 600, color }}>{value}</span>
  </div>
);

export default LeaveBalances;
