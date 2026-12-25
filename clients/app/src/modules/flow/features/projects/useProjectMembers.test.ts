import { act, renderHook } from '@testing-library/react';
import { err } from '@voxire/api';
import { QueryClient, QueryClientProvider } from '@tanstack/react-query';
import { createElement, type ReactNode } from 'react';
import { toast } from 'sonner';
import { beforeEach, describe, expect, it, vi } from 'vitest';
import { useSetProjectVisibility } from '../projects-v2/useVisibility';
import {
  useInviteProjectMember,
  useTransferProjectOwnership,
  useUpdateProjectMemberRole,
} from './useProjectMembers';

const { refuse, refuseVisibility } = vi.hoisted(() => ({
  refuse: vi.fn(),
  refuseVisibility: vi.fn(),
}));
vi.mock('../../shared/services/flowApi', () => ({
  flowApi: {
    inviteProjectMember: refuse,
    updateProjectMemberRole: refuse,
    transferProjectOwnership: refuse,
  },
}));
vi.mock('../../shared/lib/clients', () => ({
  projectV2: { setProjectVisibility: refuseVisibility },
}));
vi.mock('sonner', () => ({ toast: { error: vi.fn(), success: vi.fn() } }));
vi.mock('react-i18next', () => ({ useTranslation: () => ({ t: (key: string) => key }) }));

type Hook = () => { mutateAsync: (input: never) => Promise<unknown> };

async function failed(hook: Hook, input: unknown, status: number) {
  const refusal = Object.assign(new Error('refused'), { status });
  refuse.mockResolvedValue(err(refusal));
  // This hook calls the generated client itself, whose error names the status differently.
  refuseVisibility.mockRejectedValue(
    Object.assign(new Error('refused'), { statusCode: status, body: '{}' })
  );
  const client = new QueryClient();
  const { result } = renderHook(hook, {
    wrapper: ({ children }: { children: ReactNode }) =>
      createElement(QueryClientProvider, { client }, children),
  });
  await act(() => result.current.mutateAsync(input as never).catch(() => undefined));
  expect(toast.error).toHaveBeenCalledOnce();
  return vi.mocked(toast.error).mock.calls[0][0];
}

describe('a project setting the server refuses', () => {
  beforeEach(() => {
    vi.clearAllMocks();
  });

  it.each([
    [
      'invite',
      () => useInviteProjectMember('1'),
      { email: 'a@b.c', role: 'member' },
      'projectMember.notFoundByEmail',
    ],
    [
      'role',
      () => useUpdateProjectMemberRole('1'),
      { project_id: 1, user_id: 2, role: 'admin' },
      'projectMember.roleUpdateFailed',
    ],
    [
      'transfer',
      () => useTransferProjectOwnership(),
      { project_id: 1, new_owner_id: 2 },
      'projectMember.transferFailed',
    ],
    [
      'visibility',
      () => useSetProjectVisibility(),
      { id: '1', visibility: 'public' },
      'project.visibilityFailed',
    ],
  ] as [string, Hook, unknown, string][])('says why: %s', async (_name, hook, input, other) => {
    expect(await failed(hook, input, 409)).toBe('flowToasts.project.followUpsClosed');
    vi.clearAllMocks();
    expect(await failed(hook, input, 500)).toBe(`flowToasts.${other}`);
  });
});
