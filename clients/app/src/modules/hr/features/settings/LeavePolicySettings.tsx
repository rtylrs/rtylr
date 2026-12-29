import { GuideBeside } from '../../../../shared/components/GuideBeside';
import React, { useState } from 'react';
import { useTranslation } from 'react-i18next';
import { Calendar } from 'lucide-react';
import { toast } from 'sonner';
import { HelmetContainer } from '@voxire/components';
import { EmptyState } from '@voxire/ui';
import { useCreateLeaveType, useListLeaveTypes } from '../../shared/hooks/queries/useLeave';
import { toLocalIso } from '../../shared/lib/dateUtils';
import LeavePolicyEditForm from './LeavePolicyEditForm';
import {
  Button,
  Card,
  Input,
  Label,
  Pill,
  QueryError,
  SectionHeader,
  Skeleton,
} from '../../shared/components/ui';

function formatCreatedDate(unixSeconds?: string): string | null {
  const parsed = Number(unixSeconds);
  if (!Number.isFinite(parsed) || parsed <= 0) return null;
  return toLocalIso(new Date(parsed * 1000));
}

const LeavePolicySettings = (): React.JSX.Element => {
  const { t } = useTranslation('hrCommon');
  const { data: leaveTypes, isLoading, isError, isFetching, refetch } = useListLeaveTypes();
  const createLeaveType = useCreateLeaveType();
  const [name, setName] = useState('');
  const [annualDays, setAnnualDays] = useState(15);
  const [maxCarryoverDays, setMaxCarryoverDays] = useState(0);
  const [minNoticeDays, setMinNoticeDays] = useState(0);
  const [isPaid, setIsPaid] = useState(true);
  const [requiresApproval, setRequiresApproval] = useState(true);
  const [editingId, setEditingId] = useState<string | null>(null);

  const save = (event: React.FormEvent): void => {
    event.preventDefault();
    if (!name.trim() || annualDays < 1 || maxCarryoverDays < 0 || minNoticeDays < 0) {
      toast.error(t('hrLeave.policy.nameAndLimitsRequired'));
      return;
    }
    createLeaveType.mutate(
      {
        name: name.trim(),
        isPaid,
        requiresApproval,
        accrualRule: 'annual',
        accrualAmount: annualDays,
        maxCarryoverDays,
        minNoticeDays,
      },
      {
        onSuccess: () => {
          setName('');
          setAnnualDays(15);
          setMaxCarryoverDays(0);
          setMinNoticeDays(0);
        },
      }
    );
  };

  return (
    <>
      <HelmetContainer title={t('hrLeave.policies.pageTitle')} />
      <div style={{ display: 'flex', flexDirection: 'column', gap: 20, maxWidth: 680 }}>
        <SectionHeader
          guide="hr.leave-policy"
          title={t('hrLeave.policies.title')}
          subtitle={t('hrLeave.policies.subtitle')}
        />

        <div style={{ display: 'flex', flexDirection: 'column', gap: 12 }}>
          <SectionHeader guide="hr.leave-policy.edit" title={t('hrLeave.policies.existingTitle')} />

          {isError ? (
            <QueryError onRetry={() => void refetch()} isRetrying={isFetching} />
          ) : isLoading ? (
            <div style={{ display: 'flex', flexDirection: 'column', gap: 8 }}>
              {[1, 2].map((i) => (
                <Skeleton key={i} height={76} />
              ))}
            </div>
          ) : !leaveTypes || leaveTypes.length === 0 ? (
            <EmptyState
              icon={Calendar}
              title={t('hrLeave.policies.emptyTitle')}
              description={t('hrLeave.policies.emptyDescription')}
            />
          ) : (
            <div style={{ display: 'flex', flexDirection: 'column', gap: 8 }}>
              {leaveTypes.map((lt) => {
                const createdDate = formatCreatedDate(lt.createdAt);
                const allowanceLabel =
                  lt.accrualRule === 'monthly'
                    ? t('hrLeave.policies.perMonth', { count: lt.accrualAmount ?? 0 })
                    : t('hrLeave.policies.perYear', { count: lt.accrualAmount ?? 0 });
                return (
                  <Card key={lt.id ?? lt.name}>
                    <div
                      style={{
                        display: 'flex',
                        alignItems: 'center',
                        justifyContent: 'space-between',
                        gap: 8,
                        flexWrap: 'wrap',
                      }}
                    >
                      <span style={{ fontSize: 14, fontWeight: 700, color: 'var(--hr-text)' }}>
                        {lt.name}
                      </span>
                      <div
                        style={{ display: 'flex', gap: 6, flexWrap: 'wrap', alignItems: 'center' }}
                      >
                        <Pill
                          color={lt.isPaid ? 'var(--hr-status-approved)' : 'var(--hr-text-muted)'}
                        >
                          {lt.isPaid
                            ? t('hrLeave.policy.paidLeave')
                            : t('hrLeave.policies.unpaidLeave')}
                        </Pill>
                        {lt.requiresApproval && (
                          <Pill color="var(--hr-status-submitted)">
                            {t('hrLeave.policy.requiresApproval')}
                          </Pill>
                        )}
                        {lt.id && editingId !== lt.id && (
                          <Button
                            type="button"
                            variant="ghost"
                            onClick={() => setEditingId(lt.id ?? null)}
                            aria-label={t('hrLeave.policies.editTitle', { name: lt.name ?? '' })}
                          >
                            {t('hrLeave.policies.edit')}
                          </Button>
                        )}
                      </div>
                    </div>
                    <div
                      style={{
                        fontSize: 12,
                        color: 'var(--hr-text-muted)',
                        marginTop: 6,
                        display: 'flex',
                        gap: 12,
                        flexWrap: 'wrap',
                      }}
                    >
                      <span>{allowanceLabel}</span>
                      <span>
                        {t('hrLeave.policies.carryoverSummary', {
                          count: lt.maxCarryoverDays ?? 0,
                        })}
                      </span>
                      <span>
                        {t('hrLeave.policies.noticeSummary', {
                          count: lt.minNoticeDays ?? 0,
                        })}
                      </span>
                      {createdDate && (
                        <span>{t('hrLeave.policies.createdOn', { date: createdDate })}</span>
                      )}
                    </div>
                    {lt.id && editingId === lt.id && (
                      <LeavePolicyEditForm leaveType={lt} onDone={() => setEditingId(null)} />
                    )}
                  </Card>
                );
              })}
            </div>
          )}
        </div>

        <Card>
          <SectionHeader title={t('hrLeave.policies.createTitle')} />
          <form
            onSubmit={save}
            style={{ display: 'flex', flexDirection: 'column', gap: 16, marginTop: 14 }}
          >
            <div>
              <Label htmlFor="leave-policy-name">{t('hrCommon.name')}</Label>
              <Input
                id="leave-policy-name"
                value={name}
                onChange={(e) => setName(e.target.value)}
                placeholder={t('hrLeave.policies.namePlaceholder')}
                required
              />
            </div>
            <div>
              <Label guide="hr.leave-policy.accrual" htmlFor="leave-policy-annual">
                {t('hrLeave.policies.annualAllowance')}
              </Label>
              <Input
                id="leave-policy-annual"
                type="number"
                min={1}
                value={annualDays}
                onChange={(e) => setAnnualDays(Number(e.target.value))}
                required
              />
            </div>
            <div>
              <Label guide="hr.leave-policy.carryover" htmlFor="leave-policy-carryover">
                {t('hrLeave.policies.maxCarryover')}
              </Label>
              <Input
                id="leave-policy-carryover"
                type="number"
                min={0}
                value={maxCarryoverDays}
                onChange={(e) => setMaxCarryoverDays(Number(e.target.value))}
                required
              />
            </div>
            <div>
              <Label htmlFor="leave-policy-notice">{t('hrLeave.policies.minNotice')}</Label>
              <Input
                id="leave-policy-notice"
                type="number"
                min={0}
                value={minNoticeDays}
                onChange={(e) => setMinNoticeDays(Number(e.target.value))}
                required
              />
            </div>
            <GuideBeside guide="hr.leave-policy.approval" className="gap-4 pe-5 min-h-11">
              <label>
                <input
                  type="checkbox"
                  checked={isPaid}
                  onChange={(e) => setIsPaid(e.target.checked)}
                />{' '}
                {t('hrLeave.policy.paidLeave')}
              </label>
            </GuideBeside>
            <label>
              <input
                type="checkbox"
                checked={requiresApproval}
                onChange={(e) => setRequiresApproval(e.target.checked)}
              />{' '}
              {t('hrLeave.policy.requiresApproval')}
            </label>
            <Button type="submit" variant="primary" disabled={createLeaveType.isPending}>
              {createLeaveType.isPending
                ? t('hrLeave.policies.creating')
                : t('hrLeave.policies.createButton')}
            </Button>
          </form>
        </Card>
      </div>
    </>
  );
};

export default LeavePolicySettings;
