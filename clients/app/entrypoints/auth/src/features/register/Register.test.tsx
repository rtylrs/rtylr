// @vitest-environment happy-dom
import React from 'react';
import { describe, it, expect, vi, beforeEach, beforeAll } from 'vitest';
import { act, render, screen, fireEvent, waitFor } from '@testing-library/react';
import userEvent from '@testing-library/user-event';

vi.mock('@tanstack/react-router', () => ({
  useNavigate: () => vi.fn(),
  Link: ({ children, to }: { children: React.ReactNode; to: string }) =>
    React.createElement('a', { href: to }, children),
}));

// i18next is deliberately not mocked. An identity `t` makes an assertion and
// the component agree on a key, so neither notices the key never resolves
// (rtylr#1269). The real locale files mean the copy below also proves the lookup.

const mockMutate = vi.fn();
vi.mock('../../shared/hooks/useAuth', () => ({
  useRegisterRestaurant: () => ({
    mutate: mockMutate,
    isPending: false,
  }),
  checkEmailExists: vi.fn().mockResolvedValue({ exists: false }),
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

vi.mock('../../shared/components/PasswordStrengthMeter', () => ({
  default: () => null,
  scorePassword: () => 4,
}));

import { useUserStore } from '../../shared/stores/userStore';
import Register from './Register';
import { initTestI18n } from '../../shared/testing/i18n';

const captureRedirectLocation = (search: string): unknown[] => {
  const assigned: unknown[] = [];
  Object.defineProperty(window, 'location', {
    configurable: true,
    value: {
      search,
      set href(value: unknown) {
        assigned.push(value);
      },
    },
  });
  return assigned;
};

beforeAll(async () => {
  await initTestI18n('en');
});

describe('Register Feature Component', () => {
  beforeEach(() => {
    vi.clearAllMocks();
  });

  it('renders register input fields', () => {
    render(<Register />);
    expect(screen.getByPlaceholderText(/jane doe/i)).toBeInTheDocument();
    expect(screen.getByPlaceholderText(/my coffee shop/i)).toBeInTheDocument();
  });

  it('shows terms and privacy links next to signup without marketing consent', () => {
    render(<Register />);
    expect(screen.getByRole('link', { name: 'Terms of Service' })).toHaveAttribute(
      'href',
      'https://rtylr.com/legal/terms/'
    );
    expect(screen.getByRole('link', { name: 'Privacy Policy' })).toHaveAttribute(
      'href',
      'https://rtylr.com/legal/privacy-policy/'
    );
    expect(screen.getByText(/This does not subscribe you to marketing/)).toBeInTheDocument();
  });

  it('announces account creation while the request is pending', () => {
    useUserStore.setState({ loading: true });
    try {
      render(<Register />);
      expect(screen.getByRole('status')).toHaveTextContent('Creating account…');
      expect(screen.getByRole('button', { name: /Creating account/ })).toBeDisabled();
    } finally {
      useUserStore.setState({ loading: false });
    }
  });

  it('submits registration form with business name', async () => {
    render(<Register />);
    fireEvent.change(screen.getByPlaceholderText(/jane doe/i), { target: { value: 'Alex Smith' } });
    fireEvent.change(screen.getByPlaceholderText(/my coffee shop/i), {
      target: { value: 'Acme Coffee' },
    });
    fireEvent.change(screen.getByPlaceholderText(/you@company.com/i), {
      target: { value: 'alex@acme.com' },
    });

    const passwordInputs = screen.getAllByPlaceholderText(/characters/i);
    expect(passwordInputs[0]).toHaveAccessibleDescription(/uppercase letter/);
    for (const value of ['longbutlowercase', 'NoDigitsHere', 'nospace1', 'Ab1' + 'é'.repeat(35)]) {
      fireEvent.change(passwordInputs[0], { target: { value } });
      fireEvent.change(screen.getByPlaceholderText(/repeat password/i), { target: { value } });
      expect(screen.getByRole('button', { name: /create account/i })).toBeDisabled();
    }
    expect(screen.getByText(/72 bytes/)).toBeVisible();
    fireEvent.change(passwordInputs[0], { target: { value: 'SecurePass123' } });
    fireEvent.change(screen.getByPlaceholderText(/repeat password/i), {
      target: { value: 'SecurePass123' },
    });

    const submitBtn = screen.getByRole('button', { name: /create account/i });
    fireEvent.click(submitBtn);

    await waitFor(() => {
      expect(mockMutate).toHaveBeenCalledWith(
        expect.objectContaining({
          email: 'alex@acme.com',
          name: 'Alex Smith',
          businessName: 'Acme Coffee',
        }),
        expect.any(Object)
      );
    });
  });

  it.each(['constructor', 'api'])(
    'sends the new account to verification without an invalid redirect app id: %s',
    async (redirect) => {
      const assigned = captureRedirectLocation(`?redirect=${redirect}`);
      render(<Register />);
      fireEvent.change(screen.getByPlaceholderText(/jane doe/i), {
        target: { value: 'Alex Smith' },
      });
      fireEvent.change(screen.getByPlaceholderText(/my coffee shop/i), {
        target: { value: 'Acme Coffee' },
      });
      fireEvent.change(screen.getByPlaceholderText(/you@company.com/i), {
        target: { value: 'alex@acme.com' },
      });
      const passwordInputs = screen.getAllByPlaceholderText(/characters/i);
      fireEvent.change(passwordInputs[0], { target: { value: 'SecurePass123' } });
      fireEvent.change(screen.getByPlaceholderText(/repeat password/i), {
        target: { value: 'SecurePass123' },
      });

      fireEvent.click(screen.getByRole('button', { name: /create account/i }));
      await waitFor(() => expect(mockMutate).toHaveBeenCalledOnce());
      const options = mockMutate.mock.calls[0][1] as { onSuccess: () => void };
      options.onSuccess();

      expect(assigned).toEqual(['/verify?email=alex%40acme.com&sent=1']);
    }
  );

  it('carries the Portal page it was sent from through email verification', async () => {
    const assigned = captureRedirectLocation('?redirect=dash&returnTo=%2Fpager%2Fsetup');
    render(<Register />);
    fireEvent.change(screen.getByPlaceholderText(/my coffee shop/i), {
      target: { value: 'Bean Bar' },
    });
    fireEvent.change(screen.getByPlaceholderText(/you@company.com/i), {
      target: { value: 'alex@acme.com' },
    });
    const passwordInputs = screen.getAllByPlaceholderText(/characters/i);
    fireEvent.change(passwordInputs[0], { target: { value: 'SecurePass123' } });
    fireEvent.change(screen.getByPlaceholderText(/repeat password/i), {
      target: { value: 'SecurePass123' },
    });

    fireEvent.click(screen.getByRole('button', { name: /create account/i }));
    await waitFor(() => expect(mockMutate).toHaveBeenCalledOnce());
    const options = mockMutate.mock.calls[0][1] as { onSuccess: () => void };
    options.onSuccess();

    expect(assigned).toEqual([
      '/verify?email=alex%40acme.com&sent=1&redirect=dash&returnTo=%2Fpager%2Fsetup',
    ]);
  });

  it('starts with the business name and email a sign-up link carries, still editable', () => {
    captureRedirectLocation('?businessName=Brio+Coffee&email=owner%40brio.example');
    render(<Register />);

    const business = screen.getByPlaceholderText(/my coffee shop/i);
    expect(business).toHaveValue('Brio Coffee');
    expect(screen.getByPlaceholderText(/you@company.com/i)).toHaveValue('owner@brio.example');
    expect(screen.getAllByPlaceholderText(/characters/i)[0]).toHaveValue('');
    fireEvent.change(business, { target: { value: 'Brio' } });
    expect(business).toHaveValue('Brio');
  });
});

// happy-dom has no PageTransitionEvent.
const pageShow = (persisted: boolean): Event => Object.assign(new Event('pageshow'), { persisted });

describe('Register restored by the Back button', () => {
  const submitForm = (): void => {
    fireEvent.change(screen.getByPlaceholderText(/my coffee shop/i), {
      target: { value: 'Bean Bar' },
    });
    fireEvent.change(screen.getByPlaceholderText(/you@company.com/i), {
      target: { value: 'alex@acme.com' },
    });
    for (const field of [/at least 8 characters/i, /repeat password/i]) {
      fireEvent.change(screen.getByPlaceholderText(field), { target: { value: 'SecurePass123' } });
    }
    fireEvent.click(screen.getByRole('button', { name: /create account/i }));
  };

  beforeEach(() => {
    vi.clearAllMocks();
  });

  it('submits again only when the page comes from the browser cache', () => {
    const assigned = captureRedirectLocation('');
    render(<Register />);
    submitForm();
    const options = mockMutate.mock.calls[0][1] as { onSuccess: () => void };
    options.onSuccess();
    expect(assigned).toHaveLength(1);
    const submit = screen.getByRole('button', { name: /create account/i });

    fireEvent(window, pageShow(false));
    fireEvent.click(submit);
    expect(mockMutate).toHaveBeenCalledTimes(1);

    fireEvent(window, pageShow(true));
    fireEvent.click(submit);
    expect(mockMutate).toHaveBeenCalledTimes(2);
  });

  it('still leads to verification when restored while the account is being created', () => {
    const assigned = captureRedirectLocation('');
    const view = render(<Register />);
    try {
      submitForm();
      act(() => useUserStore.getState().setLoading(true));
      fireEvent(window, pageShow(true));

      document.cookie = 'token=synthetic; path=/';
      act(() => useUserStore.getState().login());
      expect(assigned).toEqual([]);
      const options = mockMutate.mock.calls[0][1] as { onSuccess: () => void };
      options.onSuccess();
      expect(assigned).toEqual(['/verify?email=alex%40acme.com&sent=1']);
    } finally {
      view.unmount();
      document.cookie = 'token=; max-age=0; path=/';
      useUserStore.setState({ isAuthenticated: false, loading: false });
    }
  });
});

describe('Register email field while typing (T-1171)', () => {
  const INVALID_EMAIL = 'Please enter a valid email address.';

  beforeEach(() => {
    vi.clearAllMocks();
    captureRedirectLocation('');
  });

  it('keeps focus in the email field and shows no error while a partial address is typed', async () => {
    const user = userEvent.setup();
    render(<Register />);
    const email = screen.getByLabelText('Email');

    await user.click(email);
    for (const char of 'alex@acme') {
      await user.keyboard(char);
      expect(email).toHaveFocus();
      expect(screen.queryByText(INVALID_EMAIL)).not.toBeInTheDocument();
      expect(email).not.toHaveAttribute('aria-invalid');
    }
    expect(screen.getAllByPlaceholderText(/characters/i)[0]).toHaveValue('');
  });

  it('shows the translated error once the field is left with an invalid address', async () => {
    const user = userEvent.setup();
    render(<Register />);
    const email = screen.getByLabelText('Email');

    await user.type(email, 'alex@acme');
    await user.tab();

    expect(screen.getByText(INVALID_EMAIL)).toBeInTheDocument();
    expect(email).toHaveAttribute('aria-invalid', 'true');
  });
});
