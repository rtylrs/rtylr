import React, { useState } from 'react';
import { useTranslation } from 'react-i18next';
import { toast } from 'sonner';
import type { LeaveTypePayload } from '@voxire/voxie/hr/leave/v1/types';
import { useUpdateLeaveType } from '../../shared/hooks/queries/useLeave';
import { Button, Input, Label } from '../../shared/components/ui';

type AccrualRule = 'annual' | 'monthly';

interface LeavePolicyEditFormProps {
  leaveType: LeaveTypePayload;
  onDone: () => void;
}

const selectStyle: React.CSSProperties = {
  width: '100%',
  minHeight: 44,
  fontSize: 16,
  borderRadius: 8,
  padding: '0 10px',
  background: 'var(--hr-input-bg)',
  border: '1px solid var(--hr-border)',
  color: 'var(--hr-text)',
};

/** Edits a leave type's allowance, accrual, carryover and notice period. */
const LeavePolicyEditForm = ({
  leaveType,
  onDone,
}: LeavePolicyEditFormProps): React.JSX.Element => {
  const { t } = useTranslation('hrCommon');
  const updateLeaveType = useUpdateLeaveType();
  const idPrefix = `leave-policy-${leaveType.id ?? 'edit'}`;
  const [accrualRule, setAccrualRule] = useState<AccrualRule>(
    leaveType.accrualRule === 'monthly' ? 'monthly' : 'annual'
  );
  const [allowance, setAllowance] = useState(leaveType.accrualAmount ?? 0);
  const [maxCarryoverDays, setMaxCarryoverDays] = useState(leaveType.maxCarryoverDays ?? 0);
  const [minNoticeDays, setMinNoticeDays] = useState(leaveType.minNoticeDays ?? 0);

  // Switching how days are granted keeps the yearly total the same, so
  // 21 days a year becomes 1.75 a month rather than 21 every month.
  const changeAccrualRule = (next: AccrualRule): void => {
    if (next === accrualRule) return;
    setAccrualRule(next);
    setAllowance(
      (current) => Math.round((next === 'monthly' ? current / 12 : current * 12) * 100) / 100
    );
  };

  const save = (event: React.FormEvent): void => {
    event.preventDefault();
    if (
      !leaveType.id ||
      !Number.isFinite(allowance) ||
      allowance < 0 ||
      !Number.isInteger(maxCarryoverDays) ||
      maxCarryoverDays < 0 ||
      !Number.isInteger(minNoticeDays) ||
      minNoticeDays < 0
    ) {
      toast.error(t('hrLeave.policies.editInvalid'));
      return;
    }
    updateLeaveType.mutate(
      {
        id: leaveType.id,
        body: { accrualRule, accrualAmount: allowance, maxCarryoverDays, minNoticeDays },
      },
      { onSuccess: onDone }
    );
  };

  return (
    <form
      onSubmit={save}
      aria-label={t('hrLeave.policies.editTitle', { name: leaveType.name ?? '' })}
      style={{ display: 'flex', flexDirection: 'column', gap: 14, marginTop: 14 }}
    >
      <div>
        <Label htmlFor={`${idPrefix}-rule`}>{t('hrLeave.policies.accrualRule')}</Label>
        <select
          id={`${idPrefix}-rule`}
          value={accrualRule}
          onChange={(event) =>
            changeAccrualRule(event.target.value === 'monthly' ? 'monthly' : 'annual')
          }
          style={selectStyle}
        >
          <option value="annual">{t('hrLeave.policies.accrualAnnual')}</option>
          <option value="monthly">{t('hrLeave.policies.accrualMonthly')}</option>
        </select>
      </div>
      <div>
        <Label htmlFor={`${idPrefix}-allowance`}>
          {accrualRule === 'monthly'
            ? t('hrLeave.policies.monthlyAllowance')
            : t('hrLeave.policies.annualAllowance')}
        </Label>
        <Input
          id={`${idPrefix}-allowance`}
          type="number"
          min={0}
          step="0.5"
          inputMode="decimal"
          value={allowance}
          onChange={(event) => setAllowance(Number(event.target.value))}
          required
        />
      </div>
      <div>
        <Label htmlFor={`${idPrefix}-carryover`}>{t('hrLeave.policies.maxCarryover')}</Label>
        <Input
          id={`${idPrefix}-carryover`}
          type="number"
          min={0}
          step={1}
          inputMode="numeric"
          value={maxCarryoverDays}
          onChange={(event) => setMaxCarryoverDays(Number(event.target.value))}
          required
        />
      </div>
      <div>
        <Label htmlFor={`${idPrefix}-notice`}>{t('hrLeave.policies.minNotice')}</Label>
        <Input
          id={`${idPrefix}-notice`}
          type="number"
          min={0}
          step={1}
          inputMode="numeric"
          value={minNoticeDays}
          onChange={(event) => setMinNoticeDays(Number(event.target.value))}
          required
        />
      </div>
      <p style={{ fontSize: 12, color: 'var(--hr-text-muted)', margin: 0 }}>
        {t('hrLeave.policies.editHint')}
      </p>
      <div style={{ display: 'flex', gap: 8, flexWrap: 'wrap' }}>
        <Button type="submit" variant="primary" disabled={updateLeaveType.isPending}>
          {updateLeaveType.isPending ? t('hrLeave.policies.saving') : t('hrLeave.policies.save')}
        </Button>
        <Button type="button" onClick={onDone} disabled={updateLeaveType.isPending}>
          {t('hrLeave.policies.cancelEdit')}
        </Button>
      </div>
    </form>
  );
};

export default LeavePolicyEditForm;
