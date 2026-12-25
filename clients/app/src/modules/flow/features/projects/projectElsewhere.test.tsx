// @vitest-environment happy-dom
import type { ComponentType, PropsWithChildren } from 'react';
import { beforeEach, describe, expect, it, vi } from 'vitest';
import { render, screen, waitFor } from '@testing-library/react';
import { QueryClient, QueryClientProvider } from '@tanstack/react-query';
import { ok } from '@voxire/api';
import { initTestI18n } from '../../shared/testing/i18n';

/**
 * A project in another business: the server refuses it and everything in it.
 * Each screen has to notice the project first. It used to look at its own
 * refused requests, and say "Couldn't load this" with a retry that never works.
 */
const refused = vi.hoisted(() => vi.fn());

/** Every client method answers 403. */
const refuseAll = vi.hoisted(
  () =>
    (original: Record<string, unknown>): Record<string, unknown> =>
      Object.fromEntries(
        Object.entries(original).map(([name, value]) => [
          name,
          value !== null && typeof value === 'object'
            ? new Proxy(value, { get: () => refused })
            : value,
        ])
      )
);
vi.mock('../../shared/lib/clients', async (importOriginal) =>
  refuseAll(await importOriginal<Record<string, unknown>>())
);
vi.mock('../../shared/services/flowApi', () => ({
  flowApi: new Proxy(
    {},
    {
      get: (_target, name) =>
        name === 'getProjects' ? () => Promise.resolve(ok({ projects: [] })) : refused,
    }
  ),
}));
vi.mock('@tanstack/react-router', async (importOriginal) => ({
  ...(await importOriginal<typeof import('@tanstack/react-router')>()),
  useParams: () => ({ projectId: '88' }),
  useLocation: () => ({ pathname: '/flow/p/88' }),
  useNavigate: () => vi.fn(),
  useSearch: () => ({}),
  Link: ({ children }: PropsWithChildren) => <span>{children}</span>,
}));
// The releases screen has its own switch.
vi.mock('@voxire/config', async (importOriginal) => ({
  ...(await importOriginal<typeof import('@voxire/config')>()),
  useFeatureFlag: () => true,
}));
vi.mock('../../shared/lib/useProjectRealtime', () => ({ useProjectRealtime: () => undefined }));
vi.mock('../../shared/components/ItemNotHere', () => ({
  ItemNotHere: ({ item, id }: { item: string; id: string }) => <p>{`not here: ${item} ${id}`}</p>,
}));

import ProjectBacklog from './ProjectBacklog';
import ProjectBoard from './ProjectBoard';
import ProjectCalendar from './ProjectCalendar';
import ProjectDashboard from './ProjectDashboard';
import ProjectList from './ProjectList';
import ProjectReleases from './ProjectReleases';
import ProjectTimeline from './ProjectTimeline';

const SCREENS: [string, ComponentType][] = [
  ['board', ProjectBoard],
  ['list', ProjectList],
  ['timeline', ProjectTimeline],
  ['calendar', ProjectCalendar],
  ['backlog', ProjectBacklog],
  ['dashboard', ProjectDashboard],
  ['releases', ProjectReleases],
];

beforeEach(async () => {
  await initTestI18n();
  refused
    .mockReset()
    .mockImplementation(() =>
      Promise.reject(Object.assign(new Error('refused'), { statusCode: 403 }))
    );
});

describe('a project that is in another business', () => {
  it.each(SCREENS)('is looked for there by the %s', async (_name, Screen) => {
    const client = new QueryClient({ defaultOptions: { queries: { retry: false } } });
    render(
      <QueryClientProvider client={client}>
        <Screen />
      </QueryClientProvider>
    );
    expect(await screen.findByText('not here: project 88')).toBeInTheDocument();
    // Still so once every other request has been refused too.
    await waitFor(() => expect(client.isFetching()).toBe(0));
    expect(screen.getByText('not here: project 88')).toBeInTheDocument();
    expect(screen.queryByRole('button', { name: 'Try again' })).toBeNull();
  });
});
