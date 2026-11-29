import React from 'react';
import { render, screen, fireEvent } from '@testing-library/react';
import { describe, it, expect, vi, beforeEach } from 'vitest';

vi.mock('react-i18next', () => ({
  useTranslation: () => ({ t: (key: string) => key }),
}));

vi.mock('@voxire/components', () => ({
  HelmetContainer: () => null,
}));

vi.mock('@voxire/api', () => ({
  unwrap: (value: unknown) => value,
  getOneKitErrorMessage: (_error: unknown, fallback: string) => fallback,
}));

vi.mock('@tanstack/react-query', () => ({
  useMutation: () => ({ mutate: vi.fn(), isPending: false }),
}));

vi.mock('@tanstack/react-router', () => ({
  Link: ({
    to,
    children,
    className,
  }: {
    to: string;
    children: React.ReactNode;
    className?: string;
  }) => (
    <a href={to} className={className}>
      {children}
    </a>
  ),
}));

vi.mock('sonner', () => ({
  toast: { success: vi.fn(), error: vi.fn() },
}));

const updateBusinessState = vi.hoisted(() => ({
  mutate: vi.fn(),
  isPending: false,
}));

vi.mock('../../../../../shared/hooks/queries/useBusiness', () => ({
  useUpdateBusiness: () => updateBusinessState,
}));

vi.mock('../../../../../shared/lib/clients', () => ({
  rest: { post: vi.fn() },
}));

import Email from './Email';

beforeEach(() => {
  vi.clearAllMocks();
});

describe('Email: notification preferences', () => {
  it('sends people to the shared notification settings instead of dead switches', () => {
    render(<Email />);

    const link = screen.getByRole('link', { name: 'settings.email.notificationsOpen' });
    expect(link).toHaveAttribute('href', '/settings/notifications');
    // Only the SMTP toggle is left; it reveals the server form.
    expect(screen.getAllByRole('switch')).toHaveLength(1);
    expect(document.getElementById('smtp-toggle')).not.toBeDisabled();
  });
});

describe('Email: sender identity', () => {
  it('still saves the sender fields through the config contract', () => {
    render(<Email />);

    fireEvent.change(screen.getByLabelText('settings.email.fromEmail'), {
      target: { value: 'orders@example.com' },
    });
    fireEvent.click(screen.getByRole('button', { name: 'Save changes' }));

    expect(updateBusinessState.mutate).toHaveBeenCalledWith({
      data: { senderName: '', senderEmail: 'orders@example.com', replyTo: '' },
    });
  });
});
