import React from 'react';
import { fireEvent, render, screen, waitFor } from '@testing-library/react';
import { createInstance } from 'i18next';
import { I18nextProvider } from 'react-i18next';
import { beforeEach, describe, expect, it, vi } from 'vitest';
import { ApiError } from '@voxire/voxie/hub/team/invitations/v1/client';
import arTeam from '../../locales/ar/team.json';
import enTeam from '../../locales/en/team.json';
import frTeam from '../../locales/fr/team.json';

vi.mock('@voxire/components', () => ({ HelmetContainer: () => null }));
vi.mock('@tanstack/react-router', () => ({ useNavigate: () => vi.fn() }));

const invite = vi.hoisted(() => vi.fn());
const bulkInvite = vi.hoisted(() => vi.fn());
const assignLocation = vi.hoisted(() => vi.fn());
vi.mock('../../shared/hooks/queries/useTeam', () => ({
  useInviteMember: () => ({ mutateAsync: invite, isPending: false }),
}));
vi.mock('../../shared/hooks/queries/useGroups', () => ({
  useGroups: () => ({ data: [] }),
  useBulkInvite: () => ({ mutateAsync: bulkInvite, isPending: false }),
}));
vi.mock('../../shared/hooks/queries/usePOSAccess', () => ({
  usePOSLocations: () => ({ data: [{ id: 4, name: 'Hamra' }] }),
  useAssignPOSLocation: () => ({ mutateAsync: assignLocation }),
}));
vi.mock('../../shared/hooks/queries/useSubscription', async (importOriginal) => ({
  ...(await importOriginal<typeof import('../../shared/hooks/queries/useSubscription')>()),
  useMySubscription: () => ({ data: undefined }),
}));
vi.mock('../../shared/hooks/queries/usePermissions', () => ({
  usePermissionProfiles: () => ({ data: [] }),
}));

import InviteUser from './InviteUser';

const LANGUAGES = [
  ['en', enTeam],
  ['ar', arTeam],
  ['fr', frTeam],
] as const;

describe.each(LANGUAGES)('inviting an active member in %s', (language, team) => {
  beforeEach(() => {
    assignLocation.mockReset().mockResolvedValue({});
    bulkInvite.mockReset().mockResolvedValue({
      message: '',
      results: [
        { email: 'new@example.com', userId: 8, status: 'invited', message: '' },
        {
          email: 'here@example.com',
          userId: 9,
          status: 'existing',
          message: 'already a member of this business',
        },
      ],
    });
  });

  async function open() {
    const i18n = createInstance();
    await i18n.init({
      lng: language,
      resources: { [language]: { translation: { team } } },
    });
    const { container } = render(
      <I18nextProvider i18n={i18n}>
        <InviteUser />
      </I18nextProvider>
    );
    return { i18n, container, copy: team.inviteUser };
  }

  it('returns to the email address and says why', async () => {
    invite
      .mockReset()
      .mockRejectedValue(
        new ApiError(409, JSON.stringify({ code: 'already_member', message: 'x' }))
      );
    const { copy } = await open();
    fireEvent.change(screen.getByLabelText(copy.fullNameLabel), { target: { value: 'Jane' } });
    fireEvent.change(screen.getByLabelText(copy.emailLabel), {
      target: { value: 'here@example.com' },
    });
    fireEvent.click(screen.getByRole('button', { name: copy.nextButton }));
    fireEvent.click(screen.getByRole('button', { name: copy.nextButton }));
    fireEvent.click(await screen.findByRole('button', { name: copy.sendInvitation }));

    await screen.findByText(copy.alreadyMember);
    expect(screen.getByLabelText(copy.emailLabel).getAttribute('aria-invalid')).toBe('true');
  });

  it('names who is already a member and leaves their locations alone', async () => {
    const { i18n, container, copy } = await open();
    fireEvent.click(screen.getByRole('button', { name: copy.bulkTab }));
    const emails = container.querySelector('textarea');
    if (!emails) throw new Error('no email list');
    fireEvent.change(emails, { target: { value: 'new@example.com\nhere@example.com' } });
    fireEvent.click(screen.getByRole('button', { name: /appNames.short.pos/ }));
    fireEvent.click(screen.getByRole('button', { name: /Hamra/ }));
    fireEvent.click(
      screen.getByRole('button', { name: i18n.t('team.inviteUser.bulkSend', { count: 2 }) })
    );

    await screen.findByText(copy.resultExisting);
    expect(screen.getByText(copy.resultInvited)).toBeTruthy();
    expect(screen.getByText(copy.resultExistingNote)).toBeTruthy();
    expect(screen.queryByText('already a member of this business')).toBeNull();
    await waitFor(() => expect(assignLocation).toHaveBeenCalled());
    expect(assignLocation.mock.calls.map(([call]) => call.userId)).toEqual([8]);
  });
});
