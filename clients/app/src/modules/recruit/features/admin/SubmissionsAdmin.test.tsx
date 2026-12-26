import React from 'react';
import { render, screen, fireEvent } from '@testing-library/react';
import { describe, it, expect, vi, beforeAll, beforeEach } from 'vitest';

/**
 * SubmissionsAdmin empty-state coverage. The screen has two distinct
 * empty states - true-empty (no applications at all) and
 * filtered-empty (no applications at the selected stage) - each with
 * its own message and call-to-action. This test exercises both and
 * verifies the CTAs are wired to real handlers (refetch / clear
 * filter), not just prose that references a button that does nothing.
 *
 * i18next is deliberately not mocked. An identity `t` makes an assertion and
 * the component agree on a key that may never resolve, which is exactly how
 * five suites here passed while every empty state on screen rendered its own
 * dotted path (rtylr#1270). Reading the real locale files means the English
 * below also proves the lookup.
 */

const canReadResume = vi.hoisted(() => vi.fn());
vi.mock('../../shared/hooks/useRecruitPermission', () => ({
  useRecruitPermission: (key: string) =>
    key === 'recruit:candidates:sensitive_view' && canReadResume(),
}));

const locationState = vi.hoisted(() => ({ searchStr: '' }));

vi.mock('@tanstack/react-router', () => ({
  useLocation: () => ({ pathname: '/recruit/submissions', searchStr: locationState.searchStr }),
}));

vi.mock('@voxire/components', () => ({
  HelmetContainer: () => null,
}));

vi.mock('sonner', () => ({
  toast: { error: vi.fn(), success: vi.fn(), warning: vi.fn() },
}));

const submissionsRefetch = vi.hoisted(() => vi.fn());
const useAdminSubmissionsMock = vi.hoisted(() => vi.fn());

vi.mock('../../shared/hooks/queries/useAdmin', () => ({
  useAdminSubmissions: (...args: unknown[]) => useAdminSubmissionsMock(...args),
  useUpdateSubmissionStatus: () => ({ mutate: vi.fn() }),
  useAdminFormFields: () => ({ data: { fields: [] } }),
  fetchResumeURL: vi.fn(),
}));

import SubmissionsAdmin from './SubmissionsAdmin';
import { initTestI18n } from '../../shared/testing/i18n';

beforeAll(async () => {
  await initTestI18n('en');
});

beforeEach(() => {
  vi.clearAllMocks();
  canReadResume.mockReturnValue(false);
  locationState.searchStr = '';
  useAdminSubmissionsMock.mockReturnValue({
    data: { submissions: [] },
    isLoading: false,
    refetch: submissionsRefetch,
  });
});

it('opens the full application from the card or name without toggling on status clicks', () => {
  useAdminSubmissionsMock.mockReturnValue({
    data: {
      submissions: [
        {
          id: 9,
          careerId: 1,
          candidateName: 'Maya Haddad',
          careerTitle: 'Barista',
          status: 'new',
          createdAt: '2026-12-14T10:00:00Z',
          coverLetter: 'Hello,\nI have three years of experience.',
          answersJson: '{"1":"Weekends"}',
        },
      ],
    },
  });
  render(<SubmissionsAdmin />);
  const name = screen.getByRole('button', { name: 'Maya Haddad' });
  expect(name).toHaveAttribute('aria-expanded', 'false');
  fireEvent.click(screen.getByText('Barista'));
  expect(screen.getByRole('region', { name: 'Maya Haddad' })).toHaveTextContent('Weekends');
  expect(screen.getByText('Cover Letter')).toBeVisible();
  fireEvent.click(screen.getByRole('combobox'));
  expect(name).toHaveAttribute('aria-expanded', 'true');
  fireEvent.click(name);
  expect(screen.queryByText('Weekends')).not.toBeInTheDocument();
  fireEvent.click(name);
  expect(screen.getByText('Weekends')).toBeVisible();
});

describe('SubmissionsAdmin empty state', () => {
  it('shows the true-empty message and a refresh CTA when no filter is active', () => {
    render(<SubmissionsAdmin />);

    expect(screen.getByText('No applications yet.')).toBeInTheDocument();
    expect(screen.queryByText('No applications yet at this stage.')).not.toBeInTheDocument();

    fireEvent.click(screen.getByRole('button', { name: 'Refresh' }));
    expect(submissionsRefetch).toHaveBeenCalledTimes(1);
  });

  it('switches to the filtered-empty message with a clear-filter CTA once a stage is picked', () => {
    render(<SubmissionsAdmin />);

    fireEvent.click(screen.getByRole('button', { name: 'reviewed' }));

    expect(screen.getByText('No applications yet at this stage.')).toBeInTheDocument();
    expect(screen.queryByText('No applications yet.')).not.toBeInTheDocument();

    fireEvent.click(screen.getByRole('button', { name: 'Clear filter' }));

    // Clearing the filter flips the empty state back to the
    // unfiltered message - proving the CTA calls the real filter
    // reset handler rather than just being decorative.
    expect(screen.getByText('No applications yet.')).toBeInTheDocument();
  });

  it('clears filters and highlights the linked submission from ?submission=<id>', () => {
    const scrollIntoView = vi.fn();
    Element.prototype.scrollIntoView = scrollIntoView;
    useAdminSubmissionsMock.mockReturnValue({
      data: {
        submissions: [
          {
            id: 42,
            careerId: 1,
            ownerId: 1,
            candidateName: 'Maya Haddad',
            email: 'maya@example.test',
            phone: '',
            resumeUrl: '',
            coverLetter: '',
            status: 'new',
            answersJson: '',
            careerTitle: 'Barista',
            createdAt: '2026-12-14T10:00:00Z',
            updatedAt: '2026-12-14T10:00:00Z',
          },
        ],
      },
      isLoading: false,
      refetch: submissionsRefetch,
    });

    const { rerender } = render(<SubmissionsAdmin />);
    fireEvent.click(screen.getByRole('button', { name: 'reviewed' }));
    expect(useAdminSubmissionsMock).toHaveBeenLastCalledWith('reviewed', 20, 0);

    locationState.searchStr = '?submission=42';
    rerender(<SubmissionsAdmin />);

    expect(useAdminSubmissionsMock).toHaveBeenLastCalledWith('', 20, 0);
    const row = document.getElementById('submission-42');
    expect(row).not.toBeNull();
    expect(row?.className).toContain('ring-[var(--app-recruit)]');
    expect(scrollIntoView).toHaveBeenCalled();
  });
});

describe('submission resumes', () => {
  it.each([true, false])('distinguishes missing and restricted resumes (access: %s)', (access) => {
    canReadResume.mockReturnValue(access);
    const application = {
      careerId: 1,
      careerTitle: 'Barista',
      status: 'new',
      createdAt: '2026-12-14T10:00:00Z',
    };
    useAdminSubmissionsMock.mockReturnValue({
      data: {
        submissions: [
          { ...application, id: 1, candidateName: 'Alex Chen', resumeUrl: 'resumes/1/1/cv.pdf' },
          { ...application, id: 2, candidateName: 'Maya Haddad', resumeUrl: '' },
        ],
      },
    });
    render(<SubmissionsAdmin />);
    if (access) {
      expect(screen.getByRole('button', { name: 'Resume' })).toBeInTheDocument();
      expect(screen.getByText('No resume attached')).toBeInTheDocument();
    } else {
      expect(screen.getAllByText('Resume access restricted')).toHaveLength(2);
      expect(screen.queryByRole('button', { name: 'Resume' })).not.toBeInTheDocument();
      expect(screen.queryByText('No resume attached')).not.toBeInTheDocument();
    }
  });
});
