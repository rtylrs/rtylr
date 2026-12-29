import { GuideBeside } from '../../../../shared/components/GuideBeside';
import React, { useEffect, useState } from 'react';
import { useNavigate, useParams } from '@tanstack/react-router';
import { useTranslation } from 'react-i18next';
import { HelmetContainer } from '@voxire/components';
import { ArrowLeft, Briefcase } from 'lucide-react';
import { toast } from 'sonner';
import { EmptyState } from '@voxire/ui';
import type { Staff as ApiStaff } from '@voxire/voxie/hr/staff/v1/types';
import { pageTitle } from '../../shared/lib/pageTitle';
import { canHrPermission } from '../../shared/lib/hrPermissions';
import {
  Breadcrumbs,
  Button,
  Card,
  QueryError,
  SectionHeader,
  Skeleton,
  useIsMobile,
} from '../../shared/components/ui';
import {
  useDepartmentOptions,
  useStaffRecord,
  useStaffReportingLines,
  useUpdateStaff,
} from './useStaff';

const EMPLOYMENT_TYPES = ['full_time', 'part_time', 'contractor', 'intern'] as const;
const STAFF_STATUSES = ['active', 'inactive', 'on_leave', 'terminated'] as const;

type StaffFormState = {
  firstName: string;
  lastName: string;
  email: string;
  phone: string;
  role: string;
  departmentId: string;
  managerStaffId: string;
  employmentType: string;
  status: string;
  endDate: string;
  bio: string;
  salary: string;
  hourlyRate: string;
  overtimeRate: string;
  address: string;
  emergencyContactName: string;
  emergencyContactPhone: string;
  notes: string;
};

function toDateInputValue(raw: string | undefined): string {
  if (!raw) return '';
  return raw.slice(0, 10);
}

function formFromStaff(staff: ApiStaff): StaffFormState {
  return {
    firstName: staff.firstName ?? '',
    lastName: staff.lastName ?? '',
    email: staff.email ?? '',
    phone: staff.phone ?? '',
    role: staff.role ?? '',
    departmentId: String(staff.departmentId ?? '0'),
    managerStaffId: String(staff.managerStaffId ?? '0'),
    employmentType: staff.employmentType || 'full_time',
    status: staff.status || 'active',
    endDate: toDateInputValue(staff.endDate),
    bio: staff.bio ?? '',
    salary: staff.salary != null && staff.salary > 0 ? String(staff.salary) : '',
    hourlyRate: staff.hourlyRate != null && staff.hourlyRate > 0 ? String(staff.hourlyRate) : '',
    overtimeRate:
      staff.overtimeRate != null && staff.overtimeRate > 0 ? String(staff.overtimeRate) : '',
    address: staff.address ?? '',
    emergencyContactName: staff.emergencyContactName ?? '',
    emergencyContactPhone: staff.emergencyContactPhone ?? '',
    notes: staff.notes ?? '',
  };
}

function isNotFoundError(error: unknown): boolean {
  if (!error || typeof error !== 'object') return false;
  const status =
    'status' in error
      ? (error as { status?: unknown }).status
      : 'statusCode' in error
        ? (error as { statusCode?: unknown }).statusCode
        : undefined;
  return status === 404;
}

const inputStyle: React.CSSProperties = {
  width: '100%',
  padding: '10px 12px',
  borderRadius: 8,
  border: '1px solid var(--hr-border)',
  background: 'var(--hr-input-bg, var(--hr-bg))',
  color: 'var(--hr-text)',
  fontSize: 14,
  outline: 'none',
};

const labelStyle: React.CSSProperties = {
  display: 'block',
  marginBottom: 6,
  fontSize: 12,
  fontWeight: 600,
  color: 'var(--hr-text)',
};

const StaffEdit: React.FC = () => {
  const { t } = useTranslation('hrCommon');
  const navigate = useNavigate();
  const isMobile = useIsMobile(900);
  const { id } = useParams({ strict: false });
  const parsedId = id != null ? Number(id) : NaN;
  const staffId = Number.isFinite(parsedId) && parsedId > 0 ? parsedId : null;

  const { data: staff, isLoading, isError, error, isFetching, refetch } = useStaffRecord(staffId);
  const { data: departments = [] } = useDepartmentOptions();
  const { data: reportingLines = [] } = useStaffReportingLines();
  const updateStaff = useUpdateStaff();

  const [form, setForm] = useState<StaffFormState | null>(null);
  const [errors, setErrors] = useState<Partial<Record<keyof StaffFormState, string>>>({});

  useEffect(() => {
    if (staff) {
      setForm(formFromStaff(staff));
      setErrors({});
    }
  }, [staff]);

  if (isLoading) {
    return (
      <div style={{ display: 'flex', flexDirection: 'column', gap: 14 }}>
        <Skeleton height={64} />
        <Skeleton height={280} />
      </div>
    );
  }

  if (staffId === null || (isError && isNotFoundError(error))) {
    return (
      <EmptyState
        icon={Briefcase}
        title={t('hrStaff.profile.notFoundTitle')}
        description={t('hrStaff.profile.notFoundDescription')}
        action={{
          label: t('hrStaff.profile.backToStaff'),
          onClick: () => navigate({ to: '/hr/staff' }),
        }}
      />
    );
  }

  if (isError) {
    return <QueryError isRetrying={isFetching} onRetry={() => void refetch()} />;
  }

  if (!staff) {
    return (
      <EmptyState
        icon={Briefcase}
        title={t('hrStaff.profile.notFoundTitle')}
        description={t('hrStaff.profile.notFoundDescription')}
        action={{
          label: t('hrStaff.profile.backToStaff'),
          onClick: () => navigate({ to: '/hr/staff' }),
        }}
      />
    );
  }

  if (!form) {
    return (
      <div style={{ display: 'flex', flexDirection: 'column', gap: 14 }}>
        <Skeleton height={64} />
        <Skeleton height={280} />
      </div>
    );
  }

  const displayName =
    `${staff.firstName ?? ''} ${staff.lastName ?? ''}`.trim() || staff.email || '';
  const canEditSensitive =
    canHrPermission('hr:employees:sensitive_view') || canHrPermission('hr:payroll:manage');

  const setField = <K extends keyof StaffFormState>(key: K, value: StaffFormState[K]): void => {
    setForm((prev) => (prev ? { ...prev, [key]: value } : prev));
    if (errors[key]) {
      setErrors((prev) => ({ ...prev, [key]: undefined }));
    }
  };

  const handleSubmit = (e: React.FormEvent): void => {
    e.preventDefault();

    const nextErrors: Partial<Record<keyof StaffFormState, string>> = {};
    if (!form.firstName.trim()) nextErrors.firstName = t('hrCommon.required');
    if (!form.lastName.trim()) nextErrors.lastName = t('hrCommon.required');
    if (!form.email.trim() || !/^[^\s@]+@[^\s@]+\.[^\s@]+$/.test(form.email.trim())) {
      nextErrors.email = t('hrStaff.edit.invalidEmail');
    }
    if (!form.role.trim()) nextErrors.role = t('hrCommon.required');

    const parseRate = (raw: string, fieldKey: 'salary' | 'hourlyRate' | 'overtimeRate'): number => {
      if (!raw.trim()) return 0;
      const n = Number(raw);
      if (!Number.isFinite(n) || n < 0) {
        nextErrors[fieldKey] = t('hrStaff.edit.nonNegativeNumber');
        return 0;
      }
      return n;
    };

    const salary = canEditSensitive ? parseRate(form.salary, 'salary') : 0;
    const hourlyRate = canEditSensitive ? parseRate(form.hourlyRate, 'hourlyRate') : 0;
    const overtimeRate = canEditSensitive ? parseRate(form.overtimeRate, 'overtimeRate') : 0;

    if (Object.keys(nextErrors).length > 0) {
      setErrors(nextErrors);
      return;
    }

    updateStaff.mutate(
      {
        id: staffId,
        body: {
          departmentId: form.departmentId || '0',
          managerStaffId: form.managerStaffId || '0',
          firstName: form.firstName.trim(),
          lastName: form.lastName.trim(),
          email: form.email.trim(),
          phone: form.phone.trim(),
          role: form.role.trim(),
          employmentType: form.employmentType,
          status: form.status,
          salary,
          hourlyRate,
          overtimeRate,
          endDate: form.endDate.trim(),
          address: canEditSensitive ? form.address.trim() : '',
          emergencyContactName: canEditSensitive ? form.emergencyContactName.trim() : '',
          emergencyContactPhone: canEditSensitive ? form.emergencyContactPhone.trim() : '',
          apps: staff.apps ?? '',
          notes: canEditSensitive ? form.notes.trim() : '',
          photoUrl: staff.photoUrl ?? '',
          bio: form.bio.trim(),
        },
      },
      {
        onSuccess: () => {
          toast.success(t('hrStaff.edit.saved'));
          navigate({ to: `/hr/staff/${staffId}` });
        },
      }
    );
  };

  const gridCols: React.CSSProperties = {
    display: 'grid',
    gridTemplateColumns: isMobile ? '1fr' : '1fr 1fr',
    gap: 16,
    marginTop: 12,
  };

  return (
    <>
      <HelmetContainer title={pageTitle(t('hrCommon.pageTitles.editStaff'))} />
      <div style={{ display: 'flex', flexDirection: 'column', gap: 20 }}>
        <Breadcrumbs
          items={[
            { label: t('hrNav.staff'), href: '/hr/staff' },
            { label: displayName, href: `/hr/staff/${staffId}` },
            { label: t('hrCommon.edit') },
          ]}
        />

        <div style={{ display: 'flex', alignItems: 'center', gap: 12 }}>
          <button
            type="button"
            onClick={() => navigate({ to: `/hr/staff/${staffId}` })}
            aria-label={t('hrCommon.back')}
            style={{
              display: 'inline-flex',
              alignItems: 'center',
              justifyContent: 'center',
              width: 36,
              height: 36,
              borderRadius: 8,
              border: '1px solid var(--hr-border)',
              background: 'var(--hr-hover)',
              color: 'var(--hr-text-muted)',
              cursor: 'pointer',
            }}
          >
            <ArrowLeft size={16} aria-hidden="true" />
          </button>
          <div>
            <GuideBeside guide="hr.edit-staff" className="gap-4 pe-5 min-h-11">
              <h1 style={{ margin: 0, fontSize: 20, fontWeight: 700, color: 'var(--hr-text)' }}>
                {t('hrStaff.edit.title')}
              </h1>
            </GuideBeside>
            <p style={{ margin: '2px 0 0', fontSize: 13, color: 'var(--hr-text-muted)' }}>
              {displayName}
            </p>
          </div>
        </div>

        <form
          onSubmit={handleSubmit}
          noValidate
          style={{ display: 'flex', flexDirection: 'column', gap: 20 }}
        >
          <Card>
            <SectionHeader title={t('hrStaff.edit.basicInfo')} />
            <div style={gridCols}>
              <div>
                <label htmlFor="staff-first-name" style={labelStyle}>
                  {t('hrStaff.edit.firstName')}
                </label>
                <input
                  id="staff-first-name"
                  type="text"
                  value={form.firstName}
                  onChange={(e) => setField('firstName', e.target.value)}
                  style={inputStyle}
                />
                {errors.firstName && (
                  <p style={{ margin: '4px 0 0', fontSize: 12, color: '#ef4444' }}>
                    {errors.firstName}
                  </p>
                )}
              </div>

              <div>
                <label htmlFor="staff-last-name" style={labelStyle}>
                  {t('hrStaff.edit.lastName')}
                </label>
                <input
                  id="staff-last-name"
                  type="text"
                  value={form.lastName}
                  onChange={(e) => setField('lastName', e.target.value)}
                  style={inputStyle}
                />
                {errors.lastName && (
                  <p style={{ margin: '4px 0 0', fontSize: 12, color: '#ef4444' }}>
                    {errors.lastName}
                  </p>
                )}
              </div>

              <div>
                <label htmlFor="staff-email" style={labelStyle}>
                  {t('hrCommon.email')}
                </label>
                <input
                  id="staff-email"
                  type="email"
                  value={form.email}
                  onChange={(e) => setField('email', e.target.value)}
                  style={inputStyle}
                />
                {errors.email && (
                  <p style={{ margin: '4px 0 0', fontSize: 12, color: '#ef4444' }}>
                    {errors.email}
                  </p>
                )}
              </div>

              <div>
                <label htmlFor="staff-phone" style={labelStyle}>
                  {t('hrCommon.phone')}
                </label>
                <input
                  id="staff-phone"
                  type="text"
                  value={form.phone}
                  onChange={(e) => setField('phone', e.target.value)}
                  style={inputStyle}
                />
              </div>

              <div style={{ gridColumn: isMobile ? undefined : '1 / -1' }}>
                <label htmlFor="staff-bio" style={labelStyle}>
                  {t('hrStaff.profile.aboutHeading')}
                </label>
                <textarea
                  id="staff-bio"
                  rows={3}
                  value={form.bio}
                  onChange={(e) => setField('bio', e.target.value)}
                  style={{ ...inputStyle, resize: 'vertical' }}
                />
              </div>
            </div>
          </Card>

          <Card>
            <SectionHeader title={t('hrStaff.profile.employment')} />
            <div style={gridCols}>
              <div>
                <label htmlFor="staff-role" style={labelStyle}>
                  {t('hrStaff.edit.role')}
                </label>
                <input
                  id="staff-role"
                  type="text"
                  value={form.role}
                  onChange={(e) => setField('role', e.target.value)}
                  style={inputStyle}
                />
                {errors.role && (
                  <p style={{ margin: '4px 0 0', fontSize: 12, color: '#ef4444' }}>{errors.role}</p>
                )}
              </div>

              <div>
                <label htmlFor="staff-department" style={labelStyle}>
                  {t('hrStaff.edit.department')}
                </label>
                <select
                  id="staff-department"
                  value={form.departmentId}
                  onChange={(e) => setField('departmentId', e.target.value)}
                  style={inputStyle}
                >
                  <option value="0">{t('hrStaff.edit.unassigned')}</option>
                  {departments.map((dept) => (
                    <option key={dept.id} value={String(dept.id)}>
                      {dept.name}
                    </option>
                  ))}
                </select>
              </div>

              <div>
                <GuideBeside guide="hr.edit-staff.manager" className="gap-4 pe-5 min-h-11">
                  <label htmlFor="staff-manager" style={labelStyle}>
                    {t('hrStaff.edit.manager')}
                  </label>
                </GuideBeside>
                <select
                  id="staff-manager"
                  value={form.managerStaffId}
                  onChange={(e) => setField('managerStaffId', e.target.value)}
                  style={inputStyle}
                >
                  <option value="0">{t('hrStaff.reportingLines.none')}</option>
                  {reportingLines
                    .filter((candidate) => candidate.id !== staffId)
                    .map((candidate) => (
                      <option key={candidate.id} value={String(candidate.id)}>
                        {candidate.name}
                      </option>
                    ))}
                </select>
              </div>

              <div>
                <label htmlFor="staff-employment-type" style={labelStyle}>
                  {t('hrStaff.edit.employmentType')}
                </label>
                <select
                  id="staff-employment-type"
                  value={form.employmentType}
                  onChange={(e) => setField('employmentType', e.target.value)}
                  style={inputStyle}
                >
                  {EMPLOYMENT_TYPES.map((type) => (
                    <option key={type} value={type}>
                      {t(`hrStaff.edit.employmentTypes.${type}`)}
                    </option>
                  ))}
                </select>
              </div>

              <div>
                <label htmlFor="staff-status" style={labelStyle}>
                  {t('hrCommon.status')}
                </label>
                <select
                  id="staff-status"
                  value={form.status}
                  onChange={(e) => setField('status', e.target.value)}
                  style={inputStyle}
                >
                  {STAFF_STATUSES.map((status) => (
                    <option key={status} value={status}>
                      {t(`hrStaff.edit.statuses.${status}`)}
                    </option>
                  ))}
                </select>
              </div>

              <div>
                <GuideBeside guide="hr.edit-staff.end" className="gap-4 pe-5 min-h-11">
                  <label htmlFor="staff-end-date" style={labelStyle}>
                    {t('hrStaff.edit.endDate')}
                  </label>
                </GuideBeside>
                <input
                  id="staff-end-date"
                  type="date"
                  value={form.endDate}
                  onChange={(e) => setField('endDate', e.target.value)}
                  style={inputStyle}
                />
              </div>
            </div>
          </Card>

          {canEditSensitive && (
            <Card>
              <SectionHeader
                guide="hr.edit-staff.compensation"
                title={t('hrStaff.edit.sensitiveSection')}
              />
              <div style={gridCols}>
                <div>
                  <label htmlFor="staff-salary" style={labelStyle}>
                    {t('hrStaff.edit.salary')}
                  </label>
                  <input
                    id="staff-salary"
                    type="number"
                    min="0"
                    step="any"
                    value={form.salary}
                    onChange={(e) => setField('salary', e.target.value)}
                    style={inputStyle}
                  />
                  {errors.salary && (
                    <p style={{ margin: '4px 0 0', fontSize: 12, color: '#ef4444' }}>
                      {errors.salary}
                    </p>
                  )}
                </div>

                <div>
                  <label htmlFor="staff-hourly-rate" style={labelStyle}>
                    {t('hrStaff.edit.hourlyRate')}
                  </label>
                  <input
                    id="staff-hourly-rate"
                    type="number"
                    min="0"
                    step="any"
                    value={form.hourlyRate}
                    onChange={(e) => setField('hourlyRate', e.target.value)}
                    style={inputStyle}
                  />
                  {errors.hourlyRate && (
                    <p style={{ margin: '4px 0 0', fontSize: 12, color: '#ef4444' }}>
                      {errors.hourlyRate}
                    </p>
                  )}
                </div>

                <div>
                  <label htmlFor="staff-overtime-rate" style={labelStyle}>
                    {t('hrStaff.edit.overtimeRate')}
                  </label>
                  <input
                    id="staff-overtime-rate"
                    type="number"
                    min="0"
                    step="any"
                    value={form.overtimeRate}
                    onChange={(e) => setField('overtimeRate', e.target.value)}
                    style={inputStyle}
                  />
                  {errors.overtimeRate && (
                    <p style={{ margin: '4px 0 0', fontSize: 12, color: '#ef4444' }}>
                      {errors.overtimeRate}
                    </p>
                  )}
                </div>

                <div>
                  <label htmlFor="staff-address" style={labelStyle}>
                    {t('hrCommon.address')}
                  </label>
                  <input
                    id="staff-address"
                    type="text"
                    value={form.address}
                    onChange={(e) => setField('address', e.target.value)}
                    style={inputStyle}
                  />
                </div>

                <div>
                  <label htmlFor="staff-emergency-name" style={labelStyle}>
                    {t('hrStaff.edit.emergencyContactName')}
                  </label>
                  <input
                    id="staff-emergency-name"
                    type="text"
                    value={form.emergencyContactName}
                    onChange={(e) => setField('emergencyContactName', e.target.value)}
                    style={inputStyle}
                  />
                </div>

                <div>
                  <label htmlFor="staff-emergency-phone" style={labelStyle}>
                    {t('hrStaff.edit.emergencyContactPhone')}
                  </label>
                  <input
                    id="staff-emergency-phone"
                    type="text"
                    value={form.emergencyContactPhone}
                    onChange={(e) => setField('emergencyContactPhone', e.target.value)}
                    style={inputStyle}
                  />
                </div>

                <div style={{ gridColumn: isMobile ? undefined : '1 / -1' }}>
                  <label htmlFor="staff-notes" style={labelStyle}>
                    {t('hrStaff.edit.notes')}
                  </label>
                  <textarea
                    id="staff-notes"
                    rows={3}
                    value={form.notes}
                    onChange={(e) => setField('notes', e.target.value)}
                    style={{ ...inputStyle, resize: 'vertical' }}
                  />
                </div>
              </div>
            </Card>
          )}

          <div style={{ display: 'flex', justifyContent: 'flex-end', gap: 10 }}>
            <Button
              type="button"
              variant="secondary"
              onClick={() => navigate({ to: `/hr/staff/${staffId}` })}
              disabled={updateStaff.isPending}
            >
              {t('hrCommon.cancel')}
            </Button>
            <Button type="submit" disabled={updateStaff.isPending}>
              {updateStaff.isPending ? t('hrStaff.edit.saving') : t('hrCommon.save')}
            </Button>
          </div>
        </form>
      </div>
    </>
  );
};

export default StaffEdit;
