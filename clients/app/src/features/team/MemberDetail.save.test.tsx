import React from 'react';
import { QueryClient, QueryClientProvider } from '@tanstack/react-query';
import { cleanup, fireEvent, render, screen, waitFor } from '@testing-library/react';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { useUserStore } from '../../shared/stores/userStore';
import MemberDetail from './MemberDetail';

vi.mock('react-i18next', () => ({
  useTranslation: () => ({ t: (key: string) => key }),
  Trans: ({ i18nKey }: { i18nKey: string }) => i18nKey,
}));

vi.mock('@voxire/components', () => ({ HelmetContainer: () => null }));

vi.mock('@tanstack/react-router', () => ({
  useNavigate: () => vi.fn(),
  useParams: () => ({ id: '17' }),
}));

const MEMBER_PATH = '/hub/team/members/v1/members/17';
const GROUPS_PATH = '/hub/team/groups/v1/users/17/groups';
const SAVE_PATH = '/hub/team/permissions/v1/permissions/17';

const json = (status: number, body: unknown): Response =>
  new Response(JSON.stringify(body), {
    status,
    headers: { 'Content-Type': 'application/json' },
  });

const member = {
  id: '17',
  email: 'jane@example.com',
  full_name: 'Jane Doe',
  is_active: true,
  member_type: 'member',
  licensed_app_ids: ['flow'],
  permission_profile_assignments: [
    {
      app_id: 'flow',
      permission_profile_ids: ['41'],
      assignment_source: 'explicit',
      status: 'active',
      scopes: [],
    },
  ],
};

let groupsAnswer: () => Promise<Response>;
let saves: { method: string; body: unknown }[];
let queryClient: QueryClient;

beforeEach(() => {
  saves = [];
  queryClient = new QueryClient({ defaultOptions: { queries: { retry: false } } });
  useUserStore.setState({
    user: { effectiveAccess: { dashPermissions: ['hub:team:edit'] } },
  } as Parameters<typeof useUserStore.setState>[0]);
  vi.stubGlobal('fetch', async (input: RequestInfo | URL, init?: RequestInit) => {
    const request = new Request(input, init);
    const { pathname } = new URL(request.url);
    if (pathname === MEMBER_PATH) return json(200, { user: member });
    if (pathname === GROUPS_PATH) return groupsAnswer();
    if (pathname === SAVE_PATH) {
      saves.push({ method: request.method, body: await request.json() });
      return json(200, {});
    }
    return json(200, {});
  });
});

afterEach(() => {
  cleanup();
  queryClient.clear();
  useUserStore.setState(useUserStore.getInitialState());
  vi.unstubAllGlobals();
});

const openMember = async (): Promise<void> => {
  render(
    <QueryClientProvider client={queryClient}>
      <MemberDetail />
    </QueryClientProvider>
  );
  await screen.findByRole('button', { name: 'common.edit' });
};

const groupsStatus = (): string | undefined =>
  queryClient.getQueryState(['user-groups', '17'])?.status;

const saveWithNewName = async (): Promise<void> => {
  fireEvent.click(screen.getByRole('button', { name: 'common.edit' }));
  fireEvent.change(screen.getByLabelText('team.memberDetail.nameLabel'), {
    target: { value: 'Jane Smith' },
  });
  fireEvent.click(screen.getByRole('button', { name: 'common.save' }));
  await waitFor(() => expect(saves).toHaveLength(1));
};

const SAVE_WITHOUT_GROUPS = {
  method: 'PUT',
  body: {
    user_id: '17',
    full_name: 'Jane Smith',
    member_type: 'member',
    replace_licensed_app_ids: true,
    licensed_app_ids: ['flow'],
    replace_permission_profile_assignments: true,
    permission_profile_assignments: [
      {
        app_id: 'flow',
        permission_profile_ids: ['41'],
        assignment_source: 'explicit',
        status: 'active',
        scopes: [],
      },
    ],
    replace_group_ids: false,
  },
};

describe('MemberDetail: saving a member leaves their groups alone', () => {
  it('sends no group change while the groups are still loading', async () => {
    groupsAnswer = () => new Promise<Response>(() => {});
    await openMember();
    expect(groupsStatus()).toBe('pending');

    await saveWithNewName();

    expect(saves).toEqual([SAVE_WITHOUT_GROUPS]);
  });

  it('sends no group change after the groups request was refused', async () => {
    groupsAnswer = async () => json(403, { error: 'permission denied' });
    await openMember();
    await waitFor(() => expect(groupsStatus()).toBe('error'));

    await saveWithNewName();

    expect(saves).toEqual([SAVE_WITHOUT_GROUPS]);
  });

  it('sends no group change when the groups are loaded', async () => {
    groupsAnswer = async () =>
      json(200, { groups: [{ id: '12', name: 'Managers', color: '#4583C4' }] });
    await openMember();
    await screen.findByText('Managers');

    await saveWithNewName();

    expect(saves).toEqual([SAVE_WITHOUT_GROUPS]);
  });
});
