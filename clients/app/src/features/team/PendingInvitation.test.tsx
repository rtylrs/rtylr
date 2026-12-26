import React from 'react';
import { fireEvent, render, screen, waitFor } from '@testing-library/react';
import { QueryClient, QueryClientProvider } from '@tanstack/react-query';
import i18next from 'i18next';
import { I18nextProvider } from 'react-i18next';
import { toast } from 'sonner';
import { beforeEach, describe, expect, it, vi } from 'vitest';
import { ApiError } from '@voxire/voxie/hub/team/invitations/v1/client';
import arCommon from '../../locales/ar/common.json';
import arTeam from '../../locales/ar/team.json';
import enCommon from '../../locales/en/common.json';
import enTeam from '../../locales/en/team.json';
import frCommon from '../../locales/fr/common.json';
import frTeam from '../../locales/fr/team.json';

const resendInvitation = vi.hoisted(() => vi.fn());
const access = vi.hoisted(() => ({ dashPermissions: [] as string[] }));
vi.mock('@voxire/api', () => ({
  createOneKitClient: () => ({ resendInvitation }),
  getOneKitErrorMessage: (_error: unknown, fallback: string) => fallback,
}));
vi.mock('../../shared/stores/userStore', () => ({
  useUserStore: (select: (state: unknown) => unknown) =>
    select({ user: { effectiveAccess: access } }),
}));
vi.mock('sonner', () => ({ toast: { success: vi.fn(), error: vi.fn() } }));

import { PendingInvitation } from './PendingInvitation';

describe.each([
  ['en', enTeam, enCommon],
  ['ar', arTeam, arCommon],
  ['fr', frTeam, frCommon],
] as const)('a pending invitation in %s', (language, team, common) => {
  const copy = team.memberDetail;
  const client = new QueryClient();
  const refetch = vi.spyOn(client, 'invalidateQueries');

  beforeEach(async () => {
    vi.clearAllMocks();
    access.dashPermissions = ['hub:team:invite', 'hub:team:edit'];
    await i18next.init({
      lng: language,
      resources: { [language]: { translation: { team, common } } },
    });
  });

  function open(): void {
    render(
      <I18nextProvider i18n={i18next}>
        <QueryClientProvider client={client}>
          <PendingInvitation userId="7" />
        </QueryClientProvider>
      </I18nextProvider>
    );
  }

  it('sends one new link', async () => {
    resendInvitation.mockResolvedValue({ message: '' });
    open();
    fireEvent.click(screen.getByRole('button', { name: copy.resendInvitation }));

    const sent = await screen.findByRole('button', { name: common.toasts.invitationSent });
    fireEvent.click(sent);
    expect(resendInvitation.mock.calls).toEqual([[{ userId: '7' }]]);
    expect(toast.success).toHaveBeenCalledWith(common.toasts.invitationSent);
  });

  it('refreshes the member when the invitation was already settled', async () => {
    resendInvitation.mockRejectedValue(
      new ApiError(409, JSON.stringify({ code: 'no_pending_invitation', message: 'x' }))
    );
    open();
    fireEvent.click(screen.getByRole('button', { name: copy.resendInvitation }));

    await waitFor(() => expect(toast.error).toHaveBeenCalledWith(copy.invitationSettled));
    expect(refetch).toHaveBeenCalledWith({ queryKey: ['team'] });
  });

  it('can be tried again after a failure', async () => {
    resendInvitation.mockRejectedValue(new Error('offline'));
    open();
    fireEvent.click(screen.getByRole('button', { name: copy.resendInvitation }));

    await waitFor(() =>
      expect(toast.error).toHaveBeenCalledWith(common.toasts.failedSendInvitation)
    );
    const again = screen.getByRole<HTMLButtonElement>('button', { name: copy.resendInvitation });
    expect(again.disabled).toBe(false);
  });

  it.each([['hub:team:invite'], ['hub:team:edit']])(
    'offers no button to someone with only %s',
    (permission) => {
      access.dashPermissions = [permission];
      open();
      expect(screen.getByText(copy.invitationPendingTitle)).toBeTruthy();
      expect(screen.queryByRole('button')).toBeNull();
    }
  );
});
