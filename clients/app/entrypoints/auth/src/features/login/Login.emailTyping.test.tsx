// @vitest-environment happy-dom
import React from 'react';
import { describe, it, expect, vi, beforeAll, beforeEach } from 'vitest';
import { render, screen } from '@testing-library/react';
import userEvent from '@testing-library/user-event';

vi.mock('@tanstack/react-router', () => ({
  useNavigate: () => vi.fn(),
  useRouterState: ({ select }: { select: (s: unknown) => unknown }) =>
    select({ location: { state: {} } }),
}));

const mockMutate = vi.fn();
vi.mock('../../shared/hooks/useAuth', () => ({
  useLogin: () => ({ mutate: mockMutate, isPending: false }),
}));

vi.mock('@voxire/components', () => ({
  HelmetContainer: () => null,
  Button: ({ children, ...rest }: { children: React.ReactNode }) => (
    <button type="button" {...rest}>
      {children}
    </button>
  ),
}));

vi.mock('../../shared/components/AuthShell', () => ({
  default: ({ children }: { children: React.ReactNode }) =>
    React.createElement('div', null, children),
}));

vi.mock('@voxire/api', () => ({
  createOneKitClient: () => ({ getMe: vi.fn(), googleAuthorize: vi.fn() }),
}));

import Login from './Login';
import { initTestI18n } from '../../shared/testing/i18n';

// Real locale files, so the message below proves the translated copy is shown.
const INVALID_EMAIL = 'Please enter a valid email address.';

beforeAll(async () => {
  await initTestI18n('en');
});

describe('Login email field while typing (T-1171)', () => {
  beforeEach(() => {
    vi.clearAllMocks();
  });

  it('keeps focus in the email field and shows no error while a partial address is typed', async () => {
    const user = userEvent.setup();
    render(<Login />);
    const email = screen.getByLabelText('Email');
    const password = screen.getByLabelText('Password');

    await user.click(email);
    for (const char of 'basma@two') {
      await user.keyboard(char);
      expect(email).toHaveFocus();
      expect(screen.queryByRole('alert')).not.toBeInTheDocument();
      expect(email).not.toHaveAttribute('aria-invalid');
    }

    await user.keyboard('shots.coffee');
    expect(email).toHaveValue('basma@twoshots.coffee');
    expect(password).toHaveValue('');
  });

  it('shows no error while typing after the empty field was left first', async () => {
    const user = userEvent.setup();
    render(<Login />);
    const email = screen.getByLabelText('Email');

    await user.click(screen.getByLabelText('Password'));
    await user.click(email);
    await user.keyboard('basma@two');

    expect(email).toHaveFocus();
    expect(screen.queryByRole('alert')).not.toBeInTheDocument();
    expect(email).not.toHaveAttribute('aria-invalid');
  });

  it('shows the translated error once the field is left with an invalid address', async () => {
    const user = userEvent.setup();
    render(<Login />);
    const email = screen.getByLabelText('Email');

    await user.type(email, 'basma@twoshots');
    expect(screen.queryByText(INVALID_EMAIL)).not.toBeInTheDocument();

    await user.tab();
    expect(screen.getByRole('alert')).toHaveTextContent(INVALID_EMAIL);
    expect(email).toHaveAttribute('aria-invalid', 'true');
  });

  it('clears the error once the address is corrected', async () => {
    const user = userEvent.setup();
    render(<Login />);
    const email = screen.getByLabelText('Email');

    await user.type(email, 'basma@twoshots');
    await user.tab();
    expect(screen.getByText(INVALID_EMAIL)).toBeInTheDocument();

    await user.type(email, '.coffee');
    expect(screen.queryByText(INVALID_EMAIL)).not.toBeInTheDocument();
    expect(email).not.toHaveAttribute('aria-invalid');
  });

  it('shows the error on submit without sending an invalid address', async () => {
    const user = userEvent.setup();
    render(<Login />);

    await user.type(screen.getByLabelText('Password'), 'Password123');
    const email = screen.getByLabelText('Email');
    await user.type(email, 'basma@twoshots');
    expect(screen.queryByText(INVALID_EMAIL)).not.toBeInTheDocument();

    // Enter submits without ever leaving the email field.
    await user.keyboard('{Enter}');
    expect(email).toHaveFocus();
    expect(screen.getByText(INVALID_EMAIL)).toBeInTheDocument();
    expect(mockMutate).not.toHaveBeenCalled();
  });

  it('keeps the browser autofill hints on both fields', () => {
    render(<Login />);
    const email = screen.getByLabelText('Email');
    expect(email).toHaveAttribute('type', 'email');
    expect(email).toHaveAttribute('autocomplete', 'username');
    expect(email).toHaveAttribute('inputmode', 'email');
    expect(screen.getByLabelText('Password')).toHaveAttribute('autocomplete', 'current-password');
  });
});
