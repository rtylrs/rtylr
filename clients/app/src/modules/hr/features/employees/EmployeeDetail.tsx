import { GuideBeside } from '../../../../shared/components/GuideBeside';
import React, { useState } from 'react';
import { pageTitle } from '../../shared/lib/pageTitle';
import { useParams, useNavigate } from '@tanstack/react-router';
import { HelmetContainer } from '@voxire/components';
import { useTranslation } from 'react-i18next';
import { ArrowLeft, ShieldX } from 'lucide-react';
import { EmptyState } from '@voxire/ui';
import { useUserStore } from '../../../../shared/stores/userStore';
import { useGetEmployee } from '../../shared/hooks/queries/useEmployees';
import { canViewCompensation, canViewEveryDocument } from '../../shared/lib/hrPermissions';
import DocumentVault from '../documents/DocumentVault';

const KNOWN_CONTRACT_TYPES = new Set([
  'full_time',
  'part_time',
  'freelancer',
  'contractor',
  'intern',
]);

const KNOWN_STATUSES = new Set(['active', 'probation', 'inactive', 'terminated', 'invited']);

type Tab = 'personal' | 'employment' | 'documents';

const EmployeeDetail = (): React.JSX.Element => {
  const { t } = useTranslation('hrCommon');
  const navigate = useNavigate();
  const { id } = useParams({ strict: false });
  const employeeId = id ? Number(id) : undefined;
  const { data: employee, isLoading } = useGetEmployee(employeeId);
  const [activeTab, setActiveTab] = useState<Tab>('personal');
  const showCompensation = canViewCompensation();
  const userId = useUserStore((state) => state.user?.id);

  if (isLoading) {
    return (
      <div className="flex justify-center py-20">
        <div
          className="h-8 w-8 rounded-full border-2 animate-spin"
          style={{ borderColor: 'var(--hr-border)', borderTopColor: 'var(--accent)' }}
        />
      </div>
    );
  }

  if (!employee) {
    return (
      <div className="flex flex-col items-center gap-4 py-20">
        <p className="text-sm" style={{ color: 'var(--hr-text-muted)' }}>
          {t('hrErrors.notFound')}
        </p>
        <button
          type="button"
          onClick={() => navigate({ to: '/hr/employees' })}
          className="rounded-lg px-4 py-2 text-sm font-medium"
          style={{ background: 'var(--accent)', color: 'var(--hr-on-accent)' }}
        >
          {t('hrCommon.back')}
        </button>
      </div>
    );
  }

  const tabStyle = (tab: Tab): React.CSSProperties => ({
    minHeight: '44px',
    padding: '8px 16px',
    fontSize: '13px',
    fontWeight: 500,
    borderRadius: '8px',
    background: activeTab === tab ? 'var(--accent)' : 'transparent',
    color: activeTab === tab ? '#fff' : 'var(--hr-text-muted)',
    border: 'none',
    cursor: 'pointer',
  });

  const infoRow = (label: string, value: string | number | undefined): React.JSX.Element => (
    <div
      className="flex items-center justify-between py-2"
      style={{ borderBottom: '1px solid var(--hr-border)' }}
    >
      <span className="text-sm" style={{ color: 'var(--hr-text-muted)' }}>
        {label}
      </span>
      <span className="text-sm font-medium" style={{ color: 'var(--hr-text)' }}>
        {value ?? '-'}
      </span>
    </div>
  );

  return (
    <>
      <HelmetContainer title={pageTitle(t('hrCommon.pageTitles.employeeDetail'))} />
      <div className="flex flex-col gap-6">
        <div className="flex items-center gap-3">
          <button
            type="button"
            onClick={() => navigate({ to: '/hr/employees' })}
            className="rounded-lg p-2 transition-colors"
            style={{ background: 'var(--hr-hover)', color: 'var(--hr-text-muted)' }}
            aria-label={t('hrCommon.back')}
          >
            <ArrowLeft size={16} />
          </button>
          <div>
            <GuideBeside guide="hr.employee" className="gap-4 pe-5 min-h-11">
              <h1 className="text-lg font-semibold" style={{ color: 'var(--hr-text)' }}>
                {employee.displayName || employee.jobTitle || employee.email || `#${employee.id}`}
              </h1>
            </GuideBeside>
            <span
              className="rounded-full px-2 py-0.5 text-xs font-medium"
              style={{
                background:
                  employee.status === 'active' ? 'rgba(34,197,94,0.15)' : 'var(--hr-hover)',
                color: employee.status === 'active' ? '#22c55e' : 'var(--hr-text-muted)',
              }}
            >
              {employee.status && KNOWN_STATUSES.has(employee.status)
                ? t(`hrEmployees.statuses.${employee.status}` as const)
                : employee.status || '-'}
            </span>
          </div>
        </div>

        <div
          className="flex flex-wrap gap-1 rounded-lg p-1"
          style={{ background: 'var(--hr-hover)' }}
        >
          <button
            type="button"
            onClick={() => setActiveTab('personal')}
            style={tabStyle('personal')}
          >
            {t('hrEmployees.personalInfo')}
          </button>
          <button
            type="button"
            onClick={() => setActiveTab('employment')}
            style={tabStyle('employment')}
          >
            {t('hrEmployees.employmentInfo')}
          </button>
          <button
            type="button"
            onClick={() => setActiveTab('documents')}
            style={tabStyle('documents')}
          >
            {t('hrEmployees.documentsTab')}
          </button>
        </div>

        <div
          className="rounded-xl p-6"
          style={{ background: 'var(--hr-card)', border: '1px solid var(--hr-border)' }}
        >
          {activeTab === 'personal' && (
            <div className="flex flex-col">
              {employee.displayName && infoRow(t('hrCommon.name'), employee.displayName)}
              {employee.email && infoRow(t('hrEmployees.form.email'), employee.email)}
              {infoRow(t('hrEmployees.form.userId'), employee.userId)}
              {employee.jobTitle && infoRow(t('hrEmployees.form.jobTitle'), employee.jobTitle)}
              {infoRow(t('hrEmployees.form.currency'), employee.currency)}
            </div>
          )}

          {activeTab === 'employment' && (
            <div className="flex flex-col">
              {infoRow(
                t('hrEmployees.contractType'),
                employee.contractType && KNOWN_CONTRACT_TYPES.has(employee.contractType)
                  ? t(`hrEmployees.contractTypes.${employee.contractType}` as const)
                  : '-'
              )}
              {infoRow(t('hrEmployees.hireDate'), employee.hireDate)}
              {infoRow(t('hrEmployees.form.probationEndDate'), employee.probationEndDate)}
              {showCompensation && (
                <GuideBeside
                  guide="hr.employee.compensation"
                  className="gap-4 pe-5 min-h-11 [&>div]:flex-1"
                >
                  {infoRow(
                    t('hrEmployees.salary'),
                    employee.monthlySalary != null && employee.currency
                      ? `${employee.monthlySalary} ${employee.currency}/mo`
                      : employee.hourlyRate != null && employee.currency
                        ? `${employee.hourlyRate} ${employee.currency}/hr`
                        : '-'
                  )}
                </GuideBeside>
              )}
              {infoRow(t('hrEmployees.form.accountCreationMode'), employee.accountCreationMode)}
            </div>
          )}

          {activeTab === 'documents' &&
            employeeId != null &&
            (canViewEveryDocument() || (!!userId && Number(employee.userId) === userId) ? (
              <DocumentVault employeeId={employeeId} />
            ) : (
              <EmptyState icon={ShieldX} title={t('hrErrors.unauthorized')} />
            ))}
        </div>
      </div>
    </>
  );
};

export default EmployeeDetail;
