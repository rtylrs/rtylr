import path from 'node:path';
import { act, cleanup, render, screen, waitFor } from '@testing-library/react';
import { QueryClient, QueryClientProvider } from '@tanstack/react-query';
import userEvent from '@testing-library/user-event';
import Shepherd, { type Tour } from 'shepherd.js';
import { afterEach, beforeAll, beforeEach, describe, expect, it, vi } from 'vitest';
import { initTestI18nFrom } from '../../test/i18nTestInstance';
import { useSettingsModalStore } from '../features/settings/settingsModalStore';
import en from '../locales/en/guide.json';
import { useUserStore } from '../shared/stores/userStore';
import { GuideIntroNote } from './GuideIntroNote';
import { guidePreferencesKey, portalGuideClient } from './guidePreferences';

function renderNote() {
  const client = new QueryClient({ defaultOptions: { queries: { retry: false } } });
  render(
    <QueryClientProvider client={client}>
      <GuideIntroNote />
    </QueryClientProvider>
  );
  return client;
}

const preferencesLoaded = (client: QueryClient) =>
  waitFor(() => expect(client.getQueryData([...guidePreferencesKey, 7])).toBeDefined());
const note = () => screen.queryByRole('region', { name: en.intro.title });
const findNote = () => screen.findByRole('region', { name: en.intro.title });

function answer(guide: { enabled?: boolean; introSeen?: boolean }) {
  vi.spyOn(portalGuideClient, 'getGuidePreferences').mockResolvedValue({
    guide: { dismissed: [], ...guide },
  });
}

let tour: Tour | null = null;
async function startTour() {
  tour = new Shepherd.Tour();
  tour.addStep({ id: 'welcome', text: 'Welcome' });
  await act(async () => {
    await tour?.start();
  });
}

beforeAll(() => initTestI18nFrom(path.resolve(import.meta.dirname, '../locales')));
beforeEach(() => {
  useUserStore.setState({ user: { id: 7 } });
  useSettingsModalStore.setState({ path: null });
  answer({ enabled: true });
  vi.spyOn(portalGuideClient, 'saveGuidePreferences').mockResolvedValue({
    guide: { enabled: true, introSeen: true },
  });
});
afterEach(() => {
  if (tour?.isActive()) tour.complete();
  tour = null;
  cleanup();
  vi.restoreAllMocks();
});

describe('GuideIntroNote', () => {
  it('renders the title and body when intro_seen is false', async () => {
    renderNote();

    expect(await findNote()).toHaveTextContent(en.intro.body);
    expect(screen.getByRole('button', { name: en.intro.openSettings })).toBeVisible();
    expect(screen.getByRole('button', { name: en.intro.dismiss })).toBeVisible();
    expect(document.body).toHaveFocus();
    expect(portalGuideClient.saveGuidePreferences).not.toHaveBeenCalled();
  });

  it.each([
    ['intro_seen is true', { enabled: true, introSeen: true }],
    ['the guide is off', { enabled: false }],
  ])('renders nothing when %s', async (_case, guide) => {
    answer(guide);
    const client = renderNote();
    await preferencesLoaded(client);

    expect(note()).not.toBeInTheDocument();
    expect(screen.queryByText(en.intro.title)).not.toBeInTheDocument();
  });

  it('renders nothing before preferences load', () => {
    vi.spyOn(portalGuideClient, 'getGuidePreferences').mockReturnValue(new Promise(() => {}));
    renderNote();

    expect(note()).not.toBeInTheDocument();
  });

  it('saves { intro_seen: true } when dismissed', async () => {
    renderNote();
    await findNote();

    await userEvent.click(screen.getByRole('button', { name: en.intro.dismiss }));

    await waitFor(() => expect(note()).not.toBeInTheDocument());
    expect(portalGuideClient.saveGuidePreferences).toHaveBeenCalledExactlyOnceWith({
      introSeen: true,
    });
    expect(useSettingsModalStore.getState().path).toBeNull();
  });

  it('opens account settings and saves { intro_seen: true }', async () => {
    renderNote();
    await findNote();

    await userEvent.click(screen.getByRole('button', { name: en.intro.openSettings }));

    expect(useSettingsModalStore.getState().path).toBe('/settings/account');
    await waitFor(() => expect(note()).not.toBeInTheDocument());
    expect(portalGuideClient.saveGuidePreferences).toHaveBeenCalledExactlyOnceWith({
      introSeen: true,
    });
  });

  it('stays hidden while a tour is active and appears once it completes', async () => {
    await startTour();
    const client = renderNote();
    await preferencesLoaded(client);
    expect(note()).not.toBeInTheDocument();

    act(() => tour?.complete());

    expect(await findNote()).toBeInTheDocument();
  });

  it('leaves the screen when a tour starts and returns when it is cancelled', async () => {
    renderNote();
    await findNote();

    await startTour();
    expect(note()).not.toBeInTheDocument();

    await act(async () => {
      await tour?.cancel();
    });
    expect(note()).toBeInTheDocument();
  });
});
