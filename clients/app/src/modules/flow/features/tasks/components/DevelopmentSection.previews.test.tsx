import React from 'react';
import { fireEvent, render, screen } from '@testing-library/react';
import { describe, it, expect, vi, beforeEach } from 'vitest';
import { initTestI18n } from '../../../shared/testing/i18n';

const flags = vi.hoisted(() => ({ previews: true }));
vi.mock('@voxire/config', async (importOriginal) => ({
  ...(await importOriginal<typeof import('@voxire/config')>()),
  useFeatureFlag: (key: string) => (key === 'app.flow.previews' ? flags.previews : false),
}));
const links = vi.hoisted(() => ({ data: [] as Array<Record<string, unknown>> }));
vi.mock('../useTaskLinks', () => ({ useTaskLinks: () => ({ data: links.data }) }));
const pullRequests = vi.hoisted(() => ({ data: [] as Array<Record<string, unknown>> }));
vi.mock('../useTaskPullRequests', () => ({
  useTaskPullRequests: () => ({ data: pullRequests.data }),
}));

import DevelopmentSection from './DevelopmentSection';

const pr = (ref: string, state: string, previews: Array<Record<string, unknown>>) => ({
  ref,
  state,
  known: true,
  checksState: 'none',
  checks: [],
  previews,
});

beforeEach(async () => {
  await initTestI18n();
  flags.previews = true;
  links.data = [
    {
      id: '1',
      url: 'https://github.com/a/b/pull/2',
      kind: 'github_pr',
      title: 'Fix login',
      ref: 'a/b#2',
      state: 'open',
    },
    {
      id: '2',
      url: 'https://github.com/a/b/pull/1',
      kind: 'github_pr',
      title: 'Old work',
      ref: 'a/b#1',
      state: 'merged',
    },
  ];
  pullRequests.data = [
    pr('a/b#2', 'open', [
      {
        environment: 'Netlify',
        url: 'https://deploy-preview-2--acme.netlify.app',
        state: 'building',
        source: 'comment',
        updatedAt: '2026-11-30T10:05:00Z',
      },
      {
        environment: 'Preview',
        url: 'https://web-abc.vercel.app',
        logUrl: 'https://ci.example/deploy/31',
        state: 'ready',
        source: 'deployment',
        updatedAt: '2026-11-30T10:00:00Z',
      },
      {
        environment: 'Expo',
        url: 'https://expo.dev/accounts/acme/projects/app/builds/42',
        state: 'failed',
        source: 'comment',
        updatedAt: '2026-11-30T09:00:00Z',
      },
    ]),
    // Newest of all, but its PR is merged and its preview probably gone.
    pr('a/b#1', 'merged', [
      {
        environment: 'Preview',
        url: 'https://old.vercel.app',
        state: 'ready',
        source: 'deployment',
        updatedAt: '2026-11-30T11:00:00Z',
      },
    ]),
  ];
});

describe('DevelopmentSection previews (T-377)', () => {
  it('opens the newest ready preview of an open PR and lists each environment', () => {
    render(<DevelopmentSection taskId="1" />);
    expect(screen.getByRole('link', { name: 'Open preview' })).toHaveAttribute(
      'href',
      'https://web-abc.vercel.app'
    );
    const lists = screen.getAllByRole('list', { name: 'Previews' });
    expect(lists[0]).toHaveTextContent('Netlify');
    expect(lists[0]).toHaveTextContent('Building');
    expect(screen.getByRole('link', { name: 'Build log' })).toHaveAttribute(
      'href',
      'https://ci.example/deploy/31'
    );
    expect(screen.getByRole('link', { name: 'Open build' })).toHaveAttribute(
      'href',
      'https://expo.dev/accounts/acme/projects/app/builds/42'
    );
    fireEvent.click(screen.getByRole('button', { name: 'QR code' }));
    expect(screen.getByText('Scan to open the build on a phone')).toBeInTheDocument();
  });

  it('shows no preview button while no open PR has a ready preview', () => {
    pullRequests.data = [
      pr('a/b#2', 'open', [{ environment: 'Preview', url: '', state: 'building', updatedAt: '' }]),
      pr('a/b#1', 'merged', [
        { environment: 'Preview', url: 'https://old.vercel.app', state: 'ready', updatedAt: '' },
      ]),
    ];
    render(<DevelopmentSection taskId="1" />);
    expect(screen.queryByRole('link', { name: 'Open preview' })).toBeNull();
  });

  it('shows no previews at all while app.flow.previews is off', () => {
    flags.previews = false;
    render(<DevelopmentSection taskId="1" />);
    expect(screen.queryByRole('link', { name: 'Open preview' })).toBeNull();
    expect(screen.queryByRole('list', { name: 'Previews' })).toBeNull();
  });
});
