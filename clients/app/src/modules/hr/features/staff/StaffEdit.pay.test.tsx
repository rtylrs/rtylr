import React from 'react';
import path from 'node:path';
import { fireEvent, render, screen } from '@testing-library/react';
import i18n from 'i18next';
import { beforeEach, describe, expect, it, vi } from 'vitest';
import { createEffectiveAccess } from '../../../../../test/effectiveAccess';
import { initTestI18nFrom } from '../../../../../test/i18nTestInstance';

const mocks = vi.hoisted(() => ({
  effectiveAccess: undefined as unknown,
  staff: undefined as unknown,
  mutate: vi.fn(),
}));

vi.mock('../../../../shared/stores/userStore', () => {
  const state = () => ({
    userId: '50',
    user: { effectiveAccess: mocks.effectiveAccess },
    effectiveAccess: mocks.effectiveAccess,
  });
  return {
    useUserStore: Object.assign(
      (selector: (current: ReturnType<typeof state>) => unknown) => selector(state()),
      { getState: state }
    ),
  };
});
vi.mock('@voxire/components', () => ({ HelmetContainer: () => null }));
vi.mock('@tanstack/react-router', () => ({
  Link: ({ children, to }: { children: React.ReactNode; to: string }) => (
    <a href={to}>{children}</a>
  ),
  useNavigate: () => vi.fn(),
  useParams: () => ({ id: '14' }),
}));
vi.mock('./useStaff', () => ({
  useStaffRecord: () => ({ data: mocks.staff, isLoading: false, isError: false }),
  useDepartmentOptions: () => ({ data: [] }),
  useStaffReportingLines: () => ({ data: [] }),
  useUpdateStaff: () => ({ mutate: mocks.mutate, isPending: false }),
}));

import StaffEdit from './StaffEdit';

const NADIA = {
  id: '14',
  firstName: 'Nadia',
  lastName: 'Haddad',
  email: 'nadia@example.com',
  role: 'Barista',
  employmentType: 'full_time',
  status: 'active',
  salary: 2400,
  hourlyRate: 15.75,
  overtimeRate: 0,
};

const field = (name: string): HTMLElement => screen.getByLabelText(i18n.t(`hrStaff.edit.${name}`));
const type = (name: string, value: string): void => {
  fireEvent.change(field(name), { target: { value } });
};
const save = (): void => {
  fireEvent.click(screen.getByRole('button', { name: i18n.t('hrCommon.save') }));
};

describe.each(['en', 'ar', 'fr'])('the pay of a staff member in %s', (language) => {
  beforeEach(async () => {
    vi.clearAllMocks();
    mocks.staff = NADIA;
    mocks.effectiveAccess = createEffectiveAccess('hr', {
      permissions: ['hr:employees:view', 'hr:employees:manage', 'hr:employees:sensitive_view'],
    });
    await initTestI18nFrom(path.resolve(__dirname, '../../locales'), language, [
      path.resolve(__dirname, '../../../../locales'),
    ]);
    render(<StaffEdit />);
  });

  it('saves what was typed with a decimal comma', () => {
    type('salary', '2500,50');
    type('hourlyRate', '16,25');
    type('overtimeRate', '24,5');
    save();
    expect(mocks.mutate.mock.calls[0]?.[0].body).toMatchObject({
      salary: 2500.5,
      hourlyRate: 16.25,
      overtimeRate: 24.5,
    });
  });

  it.each(['salary', 'hourlyRate'])(
    'does not turn a saved %s into 0 when it is emptied',
    (name) => {
      type(name, '');
      save();
      expect(mocks.mutate).not.toHaveBeenCalled();
      expect(field(name)).toHaveFocus();
      expect(field(name)).toHaveAccessibleDescription(i18n.t('common.typedNumber.empty'));

      type(name, '0');
      save();
      expect(mocks.mutate.mock.calls[0]?.[0].body).toMatchObject({ [name]: 0 });
    }
  );

  it.each(['salary', 'hourlyRate', 'overtimeRate'])('refuses a %s it cannot read', (name) => {
    type(name, '1.500');
    save();
    expect(mocks.mutate).not.toHaveBeenCalled();
    expect(field(name)).toHaveValue('1.500');
    expect(field(name)).toBeInvalid();
  });

  it('saves untouched pay as it was', () => {
    save();
    expect(mocks.mutate.mock.calls[0]?.[0].body).toMatchObject({
      salary: 2400,
      hourlyRate: 15.75,
      overtimeRate: 0,
    });
  });
});
