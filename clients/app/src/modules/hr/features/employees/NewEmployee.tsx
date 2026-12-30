import { GuideBeside } from '../../../../shared/components/GuideBeside';
import NumberField from '../../../../shared/components/NumberField';
import { showRefused } from '../../../../shared/components/FieldError';
import { useTypedNumber } from '../../../../shared/hooks/useTypedNumber';
import React, { useState } from 'react';
import { pageTitle } from '../../shared/lib/pageTitle';
import { useNavigate } from '@tanstack/react-router';
import { HelmetContainer } from '@voxire/components';
import { useTranslation } from 'react-i18next';
import { ArrowLeft } from 'lucide-react';
import { toast } from 'sonner';
import { employeeSchema, type EmployeeFormData } from '../../shared/schemas/employeeSchema';
import {
  toCreateEmployeePayload,
  useCreateEmployee,
  useListEmployees,
} from '../../shared/hooks/queries/useEmployees';
import { useDepartments } from '../departments/useDepartments';
import { canEffectiveAccess } from '@voxire/permissions';
import { useTeam } from '../../../../shared/hooks/queries/useTeam';
import { useUserStore } from '../../../../shared/stores/userStore';
import { useAttendanceLocations } from '../../shared/hooks/queries/useAttendance';
import CreateDepartmentForm from '../departments/CreateDepartmentForm';
import CreateLocationForm from './CreateLocationForm';
import { todayIso } from '../../shared/lib/dateUtils';

function TeamMemberField({ linked, style }: { linked: Set<string>; style: React.CSSProperties }) {
  const { t } = useTranslation('hrCommon');
  const [page, setPage] = useState(1);
  const team = useTeam({ page });

  return (
    <div>
      <GuideBeside guide="hr.new-employee.member" className="gap-4 pe-5 min-h-11">
        <label className="mb-1 block text-sm font-medium" htmlFor="userId">
          {t('hrEmployees.form.teamMember')}
        </label>
      </GuideBeside>
      <select
        key={page}
        id="userId"
        style={style}
        disabled={team.isPending || team.isError}
        defaultValue="0"
        name="userId"
      >
        <option value="0">
          {team.isPending ? t('hrCommon.loading') : t('hrEmployees.form.unlinked')}
        </option>
        {team.data?.members
          .filter((m) => m.isActive && Number.isSafeInteger(Number(m.id)) && Number(m.id) > 0)
          .map((m) => (
            <option key={m.id} value={m.id} disabled={linked.has(String(m.id))}>
              {m.fullName ? `${m.fullName} (${m.email})` : m.email}
            </option>
          ))}
      </select>
      {team.isError && (
        <button type="button" onClick={() => team.refetch()}>
          {t('hrCommon.loadError')} {t('hrCommon.retry')}
        </button>
      )}
      {page > 1 && (
        <button type="button" onClick={() => setPage(page - 1)}>
          {t('hrCommon.back')}
        </button>
      )}
      {team.data?.hasMore && (
        <button type="button" onClick={() => setPage(page + 1)}>
          {t('hrCommon.next')}
        </button>
      )}
    </div>
  );
}

interface NewEmployeeProps {
  onCancel?: () => void;
  isWizardMode?: boolean;
}

const NewEmployee = ({ onCancel, isWizardMode }: NewEmployeeProps): React.JSX.Element => {
  const { t } = useTranslation('hrCommon');
  const navigate = useNavigate();
  const createEmployee = useCreateEmployee();
  const { data: existingEmployees } = useListEmployees({ limit: 1000, offset: 0 });
  const departments = useDepartments();
  const locations = useAttendanceLocations();
  const canReadTeam = useUserStore((state) =>
    canEffectiveAccess(state.user?.effectiveAccess, 'hub:team:view')
  );
  const [departmentOpen, setDepartmentOpen] = useState(false);
  const [createLocationOpen, setCreateLocationOpen] = useState(false);
  const [createdLocation, setCreatedLocation] = useState<{ id: number; name: string }>();
  const linked = new Set(existingEmployees?.employees.map((e) => String(e.userId)));

  const [form, setForm] = useState<EmployeeFormData>({
    userId: 0,
    departmentId: 0,
    locationId: 0,
    firstName: '',
    lastName: '',
    email: '',
    contractType: 'full_time',
    status: 'active',
    hireDate: todayIso(),
    currency: 'USD',
    accountCreationMode: 'hr_created',
    jobTitle: '',
  });
  const [pay, setPay] = useState({ monthlySalary: '', hourlyRate: '' });
  const [errors, setErrors] = useState<Record<string, string>>({});
  const readNumber = useTypedNumber();

  const handleSubmit = (e: React.FormEvent<HTMLFormElement>): void => {
    e.preventDefault();
    const refusedPay: Record<string, string> = {};
    const readPay = (name: keyof typeof pay): number | undefined => {
      const read = readNumber(pay[name], { decimals: 2 });
      if ('value' in read) return read.value || undefined;
      refusedPay[name] = read.problem;
      return undefined;
    };
    const result = employeeSchema.safeParse({
      ...form,
      monthlySalary: readPay('monthlySalary'),
      hourlyRate: readPay('hourlyRate'),
      userId: canReadTeam ? Number(new FormData(e.currentTarget).get('userId')) : 0,
    });
    if (!result.success || Object.keys(refusedPay).length > 0) {
      const fieldErrors: Record<string, string> = { ...refusedPay };
      for (const issue of result.error?.issues ?? []) {
        const field = issue.path[0];
        if (typeof field === 'string') {
          fieldErrors[field] = issue.message;
        }
      }
      showRefused(() => setErrors(fieldErrors));
      return;
    }
    setErrors({});
    const userIdExists = result.data.userId > 0 && linked.has(String(result.data.userId));
    if (userIdExists) {
      toast.error(t('hrEmployees.form.duplicateUserId'));
      return;
    }
    const payload = toCreateEmployeePayload(result.data);
    createEmployee.mutate(payload, {
      onSuccess: () => {
        if (isWizardMode && onCancel) {
          onCancel();
        } else {
          navigate({ to: '/hr/employees' });
        }
      },
    });
  };

  const goBack = (): void => {
    if (isWizardMode && onCancel) {
      onCancel();
    } else {
      navigate({ to: '/hr/employees' });
    }
  };

  const inputStyle: React.CSSProperties = {
    width: '100%',
    padding: '10px 12px',
    borderRadius: '8px',
    border: '1px solid var(--hr-border)',
    background: 'var(--hr-input-bg)',
    color: 'var(--hr-text)',
    fontSize: '16px',
    outline: 'none',
  };

  const field = (
    label: string,
    name: keyof EmployeeFormData,
    type: 'text' | 'date' = 'text'
  ): React.JSX.Element => (
    <div>
      <GuideBeside
        guide="hr.new-employee.pay"
        enabled={name === 'monthlySalary'}
        className="gap-4 pe-5 min-h-11"
      >
        <label
          htmlFor={name}
          className="mb-1 block text-sm font-medium"
          style={{ color: 'var(--hr-text)' }}
        >
          {label}
        </label>
      </GuideBeside>
      {name === 'monthlySalary' || name === 'hourlyRate' ? (
        <NumberField
          id={name}
          value={pay[name]}
          onChange={(text) => {
            setPay((current) => ({ ...current, [name]: text }));
            setErrors(({ [name]: _corrected, ...others }) => others);
          }}
          error={errors[name]}
          style={inputStyle}
        />
      ) : (
        <>
          <input
            id={name}
            type={type}
            value={form[name] as string | number}
            onChange={(e) => {
              const { value } = e.target;
              setForm((f) => ({ ...f, [name]: value }));
            }}
            style={inputStyle}
          />
          {errors[name] && <p className="mt-1 text-xs text-red-500">{errors[name]}</p>}
        </>
      )}
    </div>
  );

  return (
    <>
      <HelmetContainer title={pageTitle(t('hrCommon.pageTitles.newEmployee'))} />
      <div className="flex flex-col gap-6">
        <div className="flex items-center gap-3">
          <button
            type="button"
            onClick={goBack}
            className="rounded-lg p-2 transition-colors"
            style={{ background: 'var(--hr-hover)', color: 'var(--hr-text-muted)' }}
            aria-label={t('hrCommon.back')}
          >
            <ArrowLeft size={16} />
          </button>
          <GuideBeside guide="hr.new-employee" className="gap-4 pe-5 min-h-11">
            <h1 className="text-lg font-semibold" style={{ color: 'var(--hr-text)' }}>
              {t('hrEmployees.form.title')}
            </h1>
          </GuideBeside>
        </div>

        <form
          onSubmit={handleSubmit}
          className="rounded-xl p-6"
          style={{ background: 'var(--hr-card)', border: '1px solid var(--hr-border)' }}
        >
          <div className="grid grid-cols-1 gap-4 sm:grid-cols-2">
            {field(t('hrEmployees.form.firstName'), 'firstName')}
            {field(t('hrEmployees.form.lastName'), 'lastName')}
            {field(t('hrEmployees.form.email'), 'email')}
            {field(t('hrEmployees.form.jobTitle'), 'jobTitle')}
            {canReadTeam && <TeamMemberField style={inputStyle} linked={linked} />}

            <div>
              <GuideBeside guide="hr.new-employee.department" className="gap-4 pe-5 min-h-11">
                <label
                  htmlFor="departmentId"
                  className="mb-1 block text-sm font-medium"
                  style={{ color: 'var(--hr-text)' }}
                >
                  {t('hrEmployees.form.departmentId')}
                </label>
              </GuideBeside>
              <select
                id="departmentId"
                disabled={departments.isPending || departments.isError}
                value={form.departmentId}
                onChange={(e) => setForm((f) => ({ ...f, departmentId: Number(e.target.value) }))}
                style={inputStyle}
              >
                <option value={0}>
                  {departments.isPending
                    ? t('hrCommon.loading')
                    : t('hrEmployees.form.selectDepartment')}
                </option>
                {(departments.data ?? []).map((dept) => (
                  <option key={dept.id} value={dept.id}>
                    {dept.name}
                  </option>
                ))}
              </select>
              {departments.isError ? (
                <button type="button" onClick={() => departments.refetch()}>
                  {t('hrCommon.loadError')} {t('hrCommon.retry')}
                </button>
              ) : (
                <button
                  type="button"
                  className="mt-1 text-sm underline"
                  onClick={() => setDepartmentOpen(true)}
                >
                  {t('hrDepartments.addNew')}
                </button>
              )}
              {errors.departmentId && (
                <p className="mt-1 text-xs text-red-500">{errors.departmentId}</p>
              )}
            </div>

            <div>
              <GuideBeside guide="hr.new-employee.location" className="gap-4 pe-5 min-h-11">
                <label
                  htmlFor="locationId"
                  className="mb-1 block text-sm font-medium"
                  style={{ color: 'var(--hr-text)' }}
                >
                  {t('hrEmployees.form.locationId')}
                </label>
              </GuideBeside>
              <div className="flex items-center gap-2">
                <select
                  id="locationId"
                  value={form.locationId}
                  style={inputStyle}
                  onChange={(e) => setForm((f) => ({ ...f, locationId: Number(e.target.value) }))}
                >
                  <option value={0}>
                    {locations.isPending
                      ? t('hrCommon.loading')
                      : t('hrEmployees.form.selectLocation')}
                  </option>
                  {locations.data?.map((location) => (
                    <option key={location.id} value={location.id}>
                      {location.name}
                    </option>
                  ))}
                  {createdLocation &&
                    !locations.data?.some((l) => Number(l.id) === createdLocation.id) && (
                      <option value={createdLocation.id}>{createdLocation.name}</option>
                    )}
                </select>
                <button
                  type="button"
                  onClick={() => setCreateLocationOpen(true)}
                  className="whitespace-nowrap rounded-lg px-3 py-2 text-xs font-semibold"
                  style={{
                    background: 'var(--hr-hover)',
                    color: 'var(--hr-text)',
                    border: '1px solid var(--hr-border)',
                  }}
                >
                  {t('hrEmployees.form.createLocation.trigger')}
                </button>
              </div>
              {locations.isError && (
                <button type="button" onClick={() => locations.refetch()}>
                  {t('hrCommon.loadError')} {t('hrCommon.retry')}
                </button>
              )}
              {errors.locationId && (
                <p className="mt-1 text-xs text-red-500">{errors.locationId}</p>
              )}
            </div>

            {field(t('hrEmployees.form.hireDate'), 'hireDate', 'date')}
            {field(t('hrEmployees.form.currency'), 'currency')}

            <div>
              <label
                htmlFor="contractType"
                className="mb-1 block text-sm font-medium"
                style={{ color: 'var(--hr-text)' }}
              >
                {t('hrEmployees.form.contractType')}
              </label>
              <select
                id="contractType"
                value={form.contractType}
                onChange={(e) =>
                  setForm((f) => ({
                    ...f,
                    contractType: e.target.value as EmployeeFormData['contractType'],
                  }))
                }
                style={inputStyle}
              >
                <option value="full_time">{t('hrEmployees.contractTypes.full_time')}</option>
                <option value="part_time">{t('hrEmployees.contractTypes.part_time')}</option>
                <option value="freelancer">{t('hrEmployees.contractTypes.freelancer')}</option>
              </select>
            </div>

            <div>
              <label
                htmlFor="status"
                className="mb-1 block text-sm font-medium"
                style={{ color: 'var(--hr-text)' }}
              >
                {t('hrEmployees.form.status')}
              </label>
              <select
                id="status"
                value={form.status}
                onChange={(e) =>
                  setForm((f) => ({ ...f, status: e.target.value as EmployeeFormData['status'] }))
                }
                style={inputStyle}
              >
                <option value="active">{t('hrEmployees.statuses.active')}</option>
                <option value="probation">{t('hrEmployees.statuses.probation')}</option>
                <option value="inactive">{t('hrEmployees.statuses.inactive')}</option>
                <option value="terminated">{t('hrEmployees.statuses.terminated')}</option>
              </select>
            </div>

            <div>
              <GuideBeside guide="hr.new-employee.mode" className="gap-4 pe-5 min-h-11">
                <label
                  htmlFor="accountCreationMode"
                  className="mb-1 block text-sm font-medium"
                  style={{ color: 'var(--hr-text)' }}
                >
                  {t('hrEmployees.form.accountCreationMode')}
                </label>
              </GuideBeside>
              <select
                id="accountCreationMode"
                value={form.accountCreationMode}
                onChange={(e) =>
                  setForm((f) => ({
                    ...f,
                    accountCreationMode: e.target.value as EmployeeFormData['accountCreationMode'],
                  }))
                }
                style={inputStyle}
              >
                <option value="hr_created">{t('hrEmployees.form.hrCreated')}</option>
                <option value="invite_link">{t('hrEmployees.form.inviteLink')}</option>
              </select>
            </div>

            {field(t('hrEmployees.form.monthlySalary'), 'monthlySalary')}
            {field(t('hrEmployees.form.hourlyRate'), 'hourlyRate')}
          </div>

          <div className="mt-6 flex items-center justify-end gap-2">
            <button
              type="button"
              onClick={goBack}
              className="rounded-lg px-4 py-2 text-sm font-medium"
              style={{
                background: 'var(--hr-hover)',
                color: 'var(--hr-text-muted)',
                border: '1px solid var(--hr-border)',
              }}
            >
              {t('hrCommon.cancel')}
            </button>
            <button
              type="submit"
              disabled={createEmployee.isPending}
              className="rounded-lg px-5 py-2 text-sm font-medium transition-opacity disabled:opacity-50"
              style={{ background: 'var(--accent)', color: 'var(--hr-on-accent)' }}
            >
              {createEmployee.isPending ? t('hrCommon.loading') : t('hrEmployees.form.submit')}
            </button>
          </div>
        </form>
      </div>

      <CreateDepartmentForm open={departmentOpen} onClose={() => setDepartmentOpen(false)} />
      <CreateLocationForm
        open={createLocationOpen}
        onClose={() => setCreateLocationOpen(false)}
        onCreated={(location) => {
          setForm((f) => ({ ...f, locationId: location.id }));
          setCreatedLocation(location);
          void locations.refetch();
        }}
      />
    </>
  );
};

export default NewEmployee;
