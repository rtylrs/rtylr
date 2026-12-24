import React from 'react';
import { render, screen, fireEvent } from '@testing-library/react';
import { describe, it, expect, vi, beforeEach } from 'vitest';

/**
 * CareersAdmin empty state - the old copy told the admin to "Click
 * New role" without the empty state's own button doing anything.
 * This verifies the EmptyState's CTA now opens the create-role
 * drawer directly (the same setCreating(true) the header's "New
 * role" button calls).
 */

vi.mock('react-i18next', () => ({
  useTranslation: () => ({ t: (key: string) => key }),
}));

vi.mock('@voxire/components', () => ({
  HelmetContainer: () => null,
}));

vi.mock('sonner', () => ({
  toast: { error: vi.fn(), success: vi.fn(), warning: vi.fn() },
}));

const careers = vi.hoisted(() => ({
  list: [] as { id: number; title: string; isPublished: boolean }[],
}));

vi.mock('./CareerEditor', () => ({
  default: ({ onClose }: { onClose: () => void }) => (
    <div>
      <div>career-editor</div>
      <button type="button" onClick={onClose}>
        close-editor
      </button>
    </div>
  ),
}));

vi.mock('../../shared/hooks/queries/useAdmin', () => ({
  useAdminCareers: () => ({ data: { careers: careers.list }, isLoading: false }),
  useAdminSubmissions: () => ({ data: { submissions: [] } }),
  useCreateCareer: () => ({ mutate: vi.fn() }),
  useUpdateCareer: () => ({ mutate: vi.fn() }),
  useDeleteCareer: () => ({ mutate: vi.fn() }),
  useAdminCustomization: () => ({ data: { customization: null } }),
}));

import type { PermissionKey } from '@voxire/types';
import CareersAdmin from './CareersAdmin';
import { useUserStore } from '../../../../shared/stores/userStore';
import { createEffectiveAccess } from '../../../../../test/effectiveAccess';

beforeEach(() => {
  vi.clearAllMocks();
  careers.list = [];
  useUserStore.setState({
    user: { effectiveAccess: createEffectiveAccess('recruit', { isOwner: true }) },
  });
});

describe('CareersAdmin empty state', () => {
  it('shows the empty message and opens the create-role editor from its own CTA', () => {
    render(<CareersAdmin />);

    expect(screen.getByText('recruitCommon.emptyStates.rolesNone')).toBeInTheDocument();
    expect(screen.queryByText('career-editor')).not.toBeInTheDocument();

    fireEvent.click(screen.getByRole('button', { name: 'recruitCommon.emptyStates.createRole' }));

    // The CTA is wired to the same setCreating(true) the header's own
    // "New role" button uses - the editor drawer now renders.
    expect(screen.getByText('career-editor')).toBeInTheDocument();
  });
});

function signIn(...permissions: PermissionKey[]): void {
  useUserStore.setState({
    user: { effectiveAccess: createEffectiveAccess('recruit', { permissions }) },
  });
}

const button = (name: string) => screen.queryByRole('button', { name });

it('tells a viewer who can create a posting instead of asking them to', () => {
  signIn('recruit:jobs:view');
  render(<CareersAdmin />);
  expect(button('recruitAdmin.careers.newRole')).not.toBeInTheDocument();
  expect(button('recruitCommon.emptyStates.createRole')).not.toBeInTheDocument();
  expect(screen.queryByText('recruitCommon.emptyStates.rolesNone')).not.toBeInTheDocument();
  expect(screen.getByText('recruitCommon.emptyStates.rolesNoneViewer')).toBeInTheDocument();
});

it('lets a recruiter create a posting', () => {
  signIn('recruit:jobs:view', 'recruit:jobs:create');
  render(<CareersAdmin />);
  fireEvent.click(screen.getByRole('button', { name: 'recruitAdmin.careers.newRole' }));
  expect(screen.getByText('career-editor')).toBeInTheDocument();
});

it.each<[string, PermissionKey[], number, number]>([
  ['a viewer', ['recruit:jobs:view'], 0, 0],
  ['a recruiter', ['recruit:jobs:view', 'recruit:jobs:create'], 1, 0],
  ['a recruit manager', ['recruit:jobs:view', 'recruit:jobs:create', 'recruit:jobs:manage'], 2, 2],
])('offers %s only the actions they can finish', (_who, permissions, edits, archives) => {
  careers.list = [
    { id: 1, title: 'Barista', isPublished: false },
    { id: 2, title: 'Roaster', isPublished: true },
  ];
  signIn(...permissions);
  render(<CareersAdmin />);
  expect(screen.queryAllByTitle('recruitAdmin.careers.edit')).toHaveLength(edits);
  expect(screen.queryAllByTitle('recruitAdmin.careers.archive')).toHaveLength(archives);
});

describe('the address for a new posting', () => {
  it('opens the form for people who can create, and leaves when it closes', () => {
    const onNewClosed = vi.fn();
    signIn('recruit:jobs:view', 'recruit:jobs:create');
    render(<CareersAdmin openNew onNewClosed={onNewClosed} />);
    fireEvent.click(screen.getByRole('button', { name: 'close-editor' }));
    expect(onNewClosed).toHaveBeenCalledTimes(1);
  });

  it('shows a viewer the list', () => {
    signIn('recruit:jobs:view');
    render(<CareersAdmin openNew />);
    expect(screen.queryByText('career-editor')).not.toBeInTheDocument();
    expect(screen.getByText('recruitCommon.emptyStates.rolesNoneViewer')).toBeInTheDocument();
  });
});
