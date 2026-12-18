import path from 'node:path';
import React from 'react';
import { QueryClient, QueryClientProvider } from '@tanstack/react-query';
import { fireEvent, render, screen, waitFor } from '@testing-library/react';
import { beforeAll, beforeEach, describe, expect, it, vi } from 'vitest';
import { initTestI18nFrom } from '../../../../../../test/i18nTestInstance';

const hrStaffMocks = vi.hoisted(() => ({
  getMyContact: vi.fn(),
  updateMyContact: vi.fn(),
}));

vi.mock('../../../../../shared/lib/clients', () => ({
  hrStaffClient: hrStaffMocks,
}));

vi.mock('sonner', () => ({
  toast: { error: vi.fn(), success: vi.fn() },
}));

import { useUserStore } from '../../../../../shared/stores/userStore';
import EmployeeContactSettings from './EmployeeContactSettings';

function renderSection() {
  const client = new QueryClient({
    defaultOptions: { queries: { retry: false }, mutations: { retry: false } },
  });
  return render(
    <QueryClientProvider client={client}>
      <EmployeeContactSettings />
    </QueryClientProvider>
  );
}

beforeAll(async () => {
  await initTestI18nFrom(path.resolve(import.meta.dirname, '../../../../../locales'));
});

beforeEach(() => {
  vi.clearAllMocks();
  useUserStore.setState({
    user: {
      id: 10,
      businessId: '42',
      fullName: 'Nadia Khoury',
      email: 'nadia@twoshots.test',
    } as never,
  });
});

describe('EmployeeContactSettings', () => {
  it('shows contact fields when the user has an HR record and saves only allowed contact fields', async () => {
    hrStaffMocks.getMyContact.mockResolvedValue({
      hasRecord: true,
      phone: '+961 70 111 222',
      address: 'Hamra Street',
      emergencyContactName: 'Rami Khoury',
      emergencyContactPhone: '+961 3 444 555',
    });
    hrStaffMocks.updateMyContact.mockResolvedValue({
      phone: '+961 70 999 888',
      address: 'Mar Mikhael, Beirut',
      emergencyContactName: 'Lina Khoury',
      emergencyContactPhone: '+961 3 777 666',
    });

    renderSection();

    const phoneInput = await screen.findByLabelText('Phone number');
    expect(phoneInput).toHaveValue('+961 70 111 222');
    expect(screen.getByLabelText('Address')).toHaveValue('Hamra Street');
    expect(screen.getByLabelText('Emergency contact name')).toHaveValue('Rami Khoury');
    expect(screen.getByLabelText('Emergency contact phone')).toHaveValue('+961 3 444 555');

    const saveButton = screen.getByRole('button', { name: 'Save changes' });
    expect(saveButton).toBeDisabled();

    fireEvent.change(phoneInput, { target: { value: '  +961 70 999 888  ' } });
    fireEvent.change(screen.getByLabelText('Address'), {
      target: { value: 'Mar Mikhael, Beirut' },
    });
    fireEvent.change(screen.getByLabelText('Emergency contact name'), {
      target: { value: 'Lina Khoury' },
    });
    fireEvent.change(screen.getByLabelText('Emergency contact phone'), {
      target: { value: '+961 3 777 666' },
    });

    expect(saveButton).toBeEnabled();
    fireEvent.click(saveButton);

    await waitFor(() =>
      expect(hrStaffMocks.updateMyContact).toHaveBeenCalledWith({
        phone: '+961 70 999 888',
        address: 'Mar Mikhael, Beirut',
        emergencyContactName: 'Lina Khoury',
        emergencyContactPhone: '+961 3 777 666',
      })
    );
    await waitFor(() => expect(saveButton).toBeDisabled());
  });

  it('hides the section when the user has no HR record in the active business', async () => {
    hrStaffMocks.getMyContact.mockResolvedValue({
      hasRecord: false,
      phone: '',
      address: '',
      emergencyContactName: '',
      emergencyContactPhone: '',
    });

    renderSection();

    await waitFor(() => expect(hrStaffMocks.getMyContact).toHaveBeenCalledTimes(1));
    expect(screen.queryByText('Contact & emergency information')).not.toBeInTheDocument();
    expect(screen.queryByLabelText('Phone number')).not.toBeInTheDocument();
  });

  it('shows an error alert when saving fails', async () => {
    hrStaffMocks.getMyContact.mockResolvedValue({
      hasRecord: true,
      phone: '',
      address: '',
      emergencyContactName: '',
      emergencyContactPhone: '',
    });
    hrStaffMocks.updateMyContact.mockRejectedValue(new Error('network error'));

    renderSection();

    const phoneInput = await screen.findByLabelText('Phone number');
    fireEvent.change(phoneInput, { target: { value: '+961 70 123 456' } });
    fireEvent.click(screen.getByRole('button', { name: 'Save changes' }));

    expect(await screen.findByRole('alert')).toHaveTextContent(
      'Couldn’t save your contact details. Please try again.'
    );
  });

  it('does not fetch or render when there is no active business', () => {
    useUserStore.setState({
      user: {
        id: 10,
        fullName: 'Nadia Khoury',
        email: 'nadia@twoshots.test',
      } as never,
    });

    renderSection();

    expect(hrStaffMocks.getMyContact).not.toHaveBeenCalled();
    expect(screen.queryByText('Contact & emergency information')).not.toBeInTheDocument();
  });
});
