import React from 'react';
import { render, screen, fireEvent, waitFor, act } from '@testing-library/react';
import { describe, it, expect, vi, beforeEach } from 'vitest';
import type { GetReleaseChangelogResponse } from '@voxire/voxie/flow/project/v2/types';
import type { ProjectRelease } from '../useReleases';
import { initTestI18n } from '../../../shared/testing/i18n';

// Real translations; only language loading can be held, to finish loads in
// any order.
const loads = vi.hoisted(() => ({ hold: false, pending: [] as Array<() => void> }));
vi.mock('react-i18next', async (importOriginal) => {
  const actual = await importOriginal<typeof import('react-i18next')>();
  const wrapped = new WeakMap<object, object>();
  return {
    ...actual,
    useTranslation: (...args: Parameters<typeof actual.useTranslation>) => {
      const result = actual.useTranslation(...args);
      const real = result.i18n;
      if (!wrapped.has(real)) {
        wrapped.set(
          real,
          Object.assign(Object.create(real), {
            loadLanguages: (lng: string | string[]) =>
              loads.hold
                ? new Promise<void>((resolve) => loads.pending.push(resolve))
                : real.loadLanguages(lng),
          })
        );
      }
      return { ...result, t: result.t, i18n: wrapped.get(real) };
    },
  };
});
vi.mock('sonner', () => ({ toast: { success: vi.fn(), error: vi.fn() } }));
const download = vi.hoisted(() => vi.fn());
vi.mock('../../../../../shared/lib/download', () => ({ downloadTextFile: download }));
const save = vi.hoisted(() => vi.fn());
const setInternal = vi.hoisted(() => vi.fn());
const saved = vi.hoisted(() => ({ data: {} as GetReleaseChangelogResponse }));
vi.mock('../useReleases', () => ({
  useReleaseChangelog: () => ({
    data: saved.data,
    isError: false,
    isFetchedAfterMount: true,
    refetch: vi.fn(),
  }),
  useSaveChangelog: () => ({ mutate: save, isPending: false }),
  useSetReleaseTaskInternal: () => ({ mutate: setInternal, isPending: false }),
}));

import ChangelogDialog from './ChangelogDialog';

const release: ProjectRelease = {
  id: '5',
  version: 'v1.4',
  releasedAt: '2026-11-28T10:00:00Z',
  tasks: [
    { id: '7', identifier: 'T-7', title: 'Faster search', taskType: 'feature', pullRequests: [] },
    { id: '9', identifier: 'T-9', title: 'Rotate keys', taskType: 'chore', pullRequests: [] },
  ],
};

const member: GetReleaseChangelogResponse = { language: 'en', internalVisible: true };

beforeEach(async () => {
  vi.clearAllMocks();
  Object.assign(loads, { hold: false, pending: [] });
  await initTestI18n();
  saved.data = member;
});

const box = (name: 'Client' | 'Internal') =>
  screen.getByRole('textbox', { name }) as HTMLTextAreaElement;

const openDialog = (props: Partial<React.ComponentProps<typeof ChangelogDialog>> = {}) =>
  render(
    <ChangelogDialog
      open
      onOpenChange={vi.fn()}
      projectId="p1"
      release={release}
      canEdit
      {...props}
    />
  );

const chooseLanguage = (name: string) => {
  fireEvent.pointerDown(screen.getByRole('button', { name: /Language/ }), {
    button: 0,
    ctrlKey: false,
  });
  fireEvent.click(screen.getByRole('menuitem', { name }));
};

describe('ChangelogDialog (T-382)', () => {
  it('writes the changelog on open and saves it', async () => {
    openDialog();
    await waitFor(() => expect(box('Client').value).toContain('- Rotate keys'));
    expect(box('Client').value).toContain('### New');
    fireEvent.change(box('Client'), { target: { value: 'Edited for the client' } });
    fireEvent.click(screen.getByRole('button', { name: 'Save' }));
    expect(save).toHaveBeenCalledWith(
      expect.objectContaining({ releaseId: '5', client: 'Edited for the client', language: 'en' })
    );
  });

  it('a tick takes only that task out of the client text, keeps edits, and rolls back on failure', async () => {
    openDialog();
    await waitFor(() => expect(box('Client').value).toContain('- Rotate keys'));
    fireEvent.change(box('Client'), {
      target: { value: box('Client').value.replace('Faster search', 'Search is faster') },
    });

    fireEvent.click(screen.getByRole('checkbox', { name: /T-9/ }));
    expect(setInternal).toHaveBeenCalledWith(
      { releaseId: '5', taskId: '9', internalOnly: true },
      expect.anything()
    );
    expect(box('Client').value).not.toContain('Rotate keys');
    expect(box('Client').value).toContain('- Search is faster');

    // The server refuses: the box and the line come back.
    act(() => setInternal.mock.calls[0][1].onError(new Error('nope')));
    expect(screen.getByRole('checkbox', { name: /T-9/ })).not.toBeChecked();
    expect(box('Client').value).toContain('- Rotate keys');
    expect(box('Client').value).toContain('- Search is faster');
  });

  it('asks before Regenerate or a language change replaces edits', async () => {
    openDialog();
    await waitFor(() => expect(box('Client').value).toContain('### New'));
    fireEvent.change(box('Client'), { target: { value: 'My own words' } });

    fireEvent.click(screen.getByRole('button', { name: 'Regenerate' }));
    expect(screen.getByRole('alert')).toHaveTextContent('Your edits will be replaced');
    fireEvent.click(screen.getByRole('button', { name: 'Keep editing' }));
    expect(box('Client').value).toBe('My own words');

    chooseLanguage('العربية');
    fireEvent.click(screen.getByRole('button', { name: 'Replace' }));
    await waitFor(() => expect(box('Client').value).toContain('نوفمبر'));
    expect(box('Client')).toHaveAttribute('dir', 'rtl');
  });

  it('rebuilds at once when nothing was edited, and the last language chosen wins', async () => {
    openDialog();
    await waitFor(() => expect(box('Client').value).toContain('November'));
    loads.hold = true;
    chooseLanguage('العربية');
    chooseLanguage('English');
    expect(loads.pending).toHaveLength(2);
    // English finishes first, then the slower Arabic: Arabic must not land.
    await act(async () => loads.pending[1]());
    await act(async () => loads.pending[0]());
    expect(box('Client').value).toContain('November');
    expect(box('Client')).toHaveAttribute('dir', 'ltr');
  });

  it('stops Save over 20,000 characters and says so', async () => {
    openDialog();
    await waitFor(() => expect(box('Client').value).toContain('### New'));
    fireEvent.change(box('Client'), { target: { value: 'ب'.repeat(20000) } });
    expect(screen.getByRole('button', { name: 'Save' })).toBeEnabled();
    fireEvent.change(box('Client'), { target: { value: 'ب'.repeat(20001) } });
    expect(screen.getByRole('button', { name: 'Save' })).toBeDisabled();
    expect(screen.getByText(/Over 20,000 characters/)).toBeInTheDocument();
  });

  it('downloads the shown version as Markdown', async () => {
    openDialog();
    await waitFor(() => expect(box('Client').value).toContain('### New'));
    fireEvent.click(screen.getByRole('button', { name: 'Download .md' }));
    expect(download).toHaveBeenCalledWith(
      'changelog-v1.4-client.md',
      box('Client').value,
      'text/markdown;charset=utf-8'
    );
  });

  it('opens a saved changelog as saved', () => {
    saved.data = {
      ...member,
      language: 'ar',
      changelogInternal: 'Team notes',
      changelogClient: 'Saved notes',
      updatedAt: '2026-11-29T10:00:00Z',
    };
    openDialog();
    expect(box('Client').value).toBe('Saved notes');
    expect(box('Client')).toHaveAttribute('dir', 'rtl');
    fireEvent.click(screen.getByRole('tab', { name: 'Internal' }));
    expect(box('Internal').value).toBe('Team notes');
  });

  it('is read-only for someone who cannot edit, and hides the internal version below member', () => {
    saved.data = {
      language: 'en',
      internalVisible: false,
      changelogClient: 'Saved notes',
      updatedAt: '2026-11-29T10:00:00Z',
    };
    openDialog({ canEdit: false });
    expect(box('Client')).toHaveAttribute('readonly');
    expect(screen.queryByRole('tab', { name: 'Internal' })).toBeNull();
    expect(screen.queryByRole('textbox', { name: 'Internal' })).toBeNull();
    expect(screen.queryByRole('button', { name: 'Regenerate' })).toBeNull();
    expect(screen.queryByRole('button', { name: 'Save' })).toBeNull();
    expect(screen.queryByRole('checkbox')).toBeNull();
    expect(screen.getByRole('button', { name: 'Copy' })).toBeEnabled();
  });
});
