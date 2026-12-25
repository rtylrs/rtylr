import path from 'node:path';
import { act, cleanup, render, screen, waitFor } from '@testing-library/react';
import { QueryClient, QueryClientProvider } from '@tanstack/react-query';
import userEvent from '@testing-library/user-event';
import Shepherd, { type Tour } from 'shepherd.js';
import { afterEach, beforeAll, beforeEach, describe, expect, it, vi } from 'vitest';
import { initTestI18nFrom } from '../../test/i18nTestInstance';
import { useSettingsModalStore } from '../features/settings/settingsModalStore';
import en from '../locales/en/guide.json';
import { useOnboardingTour } from '../shared/hooks/useOnboardingTour';
import { onboardingClient } from '../shared/lib/clients';
import { useUserStore } from '../shared/stores/userStore';
import { GuideIntroNote } from './GuideIntroNote';
import { guidePreferencesKey, portalGuideClient } from './guidePreferences';

/** The shell on `/`: the real tour hook beside the note. */
function HomeShell() {
  useOnboardingTour(true);
  return <GuideIntroNote tourExpected />;
}

/** The note beside the shell's main region. */
function ShellWithMain() {
  return (
    <>
      <main id="main-content" tabIndex={-1} />
      <GuideIntroNote tourExpected={false} />
    </>
  );
}

function renderNote(ui = <GuideIntroNote tourExpected={false} />) {
  const client = new QueryClient({ defaultOptions: { queries: { retry: false } } });
  render(<QueryClientProvider client={client}>{ui}</QueryClientProvider>);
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
  localStorage.clear();
  vi.restoreAllMocks();
});

describe('GuideIntroNote', () => {
  it('renders the title and body when intro_seen is false', async () => {
    renderNote();

    expect(await findNote()).toBeVisible();
    expect(screen.getByText(en.intro.bodyShort)).toHaveClass('sm:hidden');
    expect(screen.getByText(en.intro.body)).toHaveClass('hidden', 'sm:block');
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

  it('moves focus to the main content when dismissed', async () => {
    renderNote(<ShellWithMain />);
    await findNote();

    await userEvent.click(screen.getByRole('button', { name: en.intro.dismiss }));

    await waitFor(() => expect(note()).not.toBeInTheDocument());
    expect(screen.getByRole('main')).toHaveFocus();
  });

  it('moves focus to the main content before settings open', async () => {
    renderNote(<ShellWithMain />);
    await findNote();
    const focusedAtOpen: (Element | null)[] = [];
    const unsubscribe = useSettingsModalStore.subscribe(() =>
      focusedAtOpen.push(document.activeElement)
    );

    await userEvent.click(screen.getByRole('button', { name: en.intro.openSettings }));
    unsubscribe();

    expect(focusedAtOpen).toEqual([screen.getByRole('main')]);
    await waitFor(() => expect(note()).not.toBeInTheDocument());
    expect(screen.getByRole('main')).toHaveFocus();
  });

  it('stays hidden while a tour is active and appears once it completes', async () => {
    await startTour();
    const client = renderNote();
    await preferencesLoaded(client);
    expect(note()).not.toBeInTheDocument();

    act(() => tour?.complete());

    expect(await findNote()).toBeInTheDocument();
  });

  it('renders nothing while a tour is due but has not started', async () => {
    const client = renderNote(<GuideIntroNote tourExpected />);
    await preferencesLoaded(client);

    expect(Shepherd.activeTour).toBeFalsy();
    expect(note()).not.toBeInTheDocument();
    expect(screen.queryByText(en.intro.title)).not.toBeInTheDocument();
  });

  it.each([
    ['the person has onboarded', () => useUserStore.setState({ user: { id: 7, onboarded: true } })],
    ['the tour is already done here', () => localStorage.setItem('rtylr-tour-done:7', '1')],
  ])('renders on the tour page when %s', async (_case, arrange) => {
    arrange();
    renderNote(<GuideIntroNote tourExpected />);

    expect(await findNote()).toBeInTheDocument();
  });

  it('appears once the due first-login tour has completed', async () => {
    vi.spyOn(onboardingClient, 'markOnboarded').mockResolvedValue({});
    const client = renderNote(<HomeShell />);
    await preferencesLoaded(client);
    await waitFor(() => expect(Shepherd.activeTour).toBeTruthy(), { timeout: 3000 });
    expect(note()).not.toBeInTheDocument();

    act(() => Shepherd.activeTour?.complete());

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
