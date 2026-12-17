import React from 'react';
import { fireEvent, render, screen, waitFor } from '@testing-library/react';
import { beforeEach, expect, it, vi } from 'vitest';

vi.mock('react-i18next', () => ({
  useTranslation: () => ({
    t: (key: string, options?: { count?: number; name?: string }) =>
      [key, options?.name, options?.count].filter((part) => part !== undefined).join(' '),
  }),
}));
vi.mock('@voxire/components', () => ({ HelmetContainer: () => null }));
vi.mock('@tanstack/react-router', () => ({
  useNavigate: () => vi.fn(),
  useSearch: () => ({}),
}));

const archive = vi.hoisted(() => vi.fn());
const role = (id: string, name: string, memberCount: number, isSystem = false) => ({
  id,
  name,
  memberCount,
  isSystem,
  description: '',
  appId: 'erp',
  permissions: [],
});

vi.mock('../../shared/hooks/queries/usePermissions', () => ({
  usePermissionProfiles: () => ({
    data: [role('7', 'Shift lead', 4), role('1', 'ERP Viewer', 9, true)],
    isLoading: false,
    isError: false,
  }),
  usePermissionCatalog: () => ({ data: undefined }),
  useCreatePermissionProfile: () => ({ mutate: vi.fn() }),
  useUpdatePermissionProfile: () => ({ mutate: vi.fn() }),
  useArchivePermissionProfile: () => ({ mutate: archive, mutateAsync: archive }),
}));

import Roles from './Roles';
import { useUserStore } from '../../shared/stores/userStore';
import { createEffectiveAccess } from '../../../test/effectiveAccess';

beforeEach(() => {
  archive.mockReset().mockResolvedValue({});
  useUserStore.setState({
    user: { effectiveAccess: createEffectiveAccess(undefined, { isOwner: true }) },
  });
  render(<Roles />);
});

const openDialog = () =>
  fireEvent.click(screen.getByRole('button', { name: 'common.archive Shift lead' }));

it('asks before archiving a role and says how many people lose it', async () => {
  openDialog();
  expect(archive).not.toHaveBeenCalled();
  const dialog = screen.getByRole('dialog');
  expect(dialog).toHaveTextContent('common.permissionProfiles.archiveTitle Shift lead');
  expect(dialog).toHaveTextContent('common.permissionProfiles.archivePeople 4');

  fireEvent.click(screen.getByRole('button', { name: 'common.archive' }));
  await waitFor(() => expect(archive).toHaveBeenCalledWith('7'));
});

it('keeps the role when the person cancels', () => {
  openDialog();
  fireEvent.click(screen.getByRole('button', { name: 'common.cancel' }));
  expect(archive).not.toHaveBeenCalled();
  expect(screen.queryByRole('dialog')).not.toBeInTheDocument();
});

it('offers no archive button on a built-in role, which cannot be archived', () => {
  expect(
    screen.queryByRole('button', { name: 'common.archive ERP Viewer' })
  ).not.toBeInTheDocument();
});
