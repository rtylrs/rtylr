import path from 'node:path';
import type { ReactNode } from 'react';
import { cleanup, render, screen, waitFor } from '@testing-library/react';
import userEvent from '@testing-library/user-event';
import { QueryClient, QueryClientProvider } from '@tanstack/react-query';
import { GuideMarker } from '@voxire/guide';
import { afterEach, beforeAll, beforeEach, describe, expect, it, vi } from 'vitest';
import { initTestI18nFrom } from '../../test/i18nTestInstance';
import en from '../locales/en/guide.json';
import { useUserStore } from '../shared/stores/userStore';
import { GuideHelpButton } from './GuideHelpButton';
import { guidePreferencesKey, portalGuideClient } from './guidePreferences';
import { GuideRevealRegion, PortalGuide } from './PortalGuide';

vi.mock('@tanstack/react-router', () => ({
  useRouterState: ({ select }: { select: (state: { location: { pathname: string } }) => string }) =>
    select({ location: { pathname: '/team' } }),
}));

function renderPage(children: ReactNode) {
  const client = new QueryClient({ defaultOptions: { queries: { retry: false } } });
  const tree = (content: ReactNode) => (
    <QueryClientProvider client={client}>
      <PortalGuide>
        <GuideHelpButton />
        {content}
      </PortalGuide>
    </QueryClientProvider>
  );
  const view = render(tree(children));
  return {
    show: (content: ReactNode) => view.rerender(tree(content)),
    preferencesLoaded: () =>
      waitFor(() => expect(client.getQueryData([...guidePreferencesKey, 7])).toBeDefined()),
  };
}

const helpButton = () => screen.queryByRole('button', { name: en.help.show });
const EMAIL = <GuideMarker topic="hub.account.email" />;
const PHONE = <GuideMarker topic="hub.account.phone" />;
const EMAIL_MARKER = { name: 'Help: Email' };
const PHONE_MARKER = { name: 'Help: Phone number' };

function answerPreferences(guide: { enabled?: boolean; dismissed?: string[] }) {
  vi.spyOn(portalGuideClient, 'getGuidePreferences').mockResolvedValue({ guide });
}

beforeAll(() => initTestI18nFrom(path.resolve(import.meta.dirname, '../locales')));
beforeEach(() => {
  useUserStore.setState({ user: { id: 7 } });
  answerPreferences({ enabled: true });
});
afterEach(() => {
  cleanup();
  vi.restoreAllMocks();
});

describe('GuideHelpButton', () => {
  it('shows only while the page has a marker', async () => {
    const page = renderPage(null);
    await page.preferencesLoaded();
    expect(helpButton()).toBeNull();

    page.show(EMAIL);
    expect(helpButton()).toBeInTheDocument();

    page.show(null);
    expect(helpButton()).toBeNull();
  });

  it('brings back a dismissed marker and hides it again', async () => {
    answerPreferences({ enabled: true, dismissed: ['hub.account.email'] });
    const ui = userEvent.setup();
    renderPage(EMAIL);
    const button = await screen.findByRole('button', { name: en.help.show });
    expect(screen.queryByRole('button', EMAIL_MARKER)).toBeNull();

    await ui.click(button);
    expect(await screen.findByRole('button', EMAIL_MARKER)).toBeInTheDocument();
    expect(button).toHaveAccessibleName(en.help.hide);

    await ui.click(button);
    expect(screen.queryByRole('button', EMAIL_MARKER)).toBeNull();
    expect(button).toHaveAccessibleName(en.help.show);
  });

  it('does not show for a marker in a window over the page', async () => {
    const page = renderPage(
      <GuideRevealRegion page="/settings/account">{EMAIL}</GuideRevealRegion>
    );
    expect(await screen.findByRole('button', EMAIL_MARKER)).toBeInTheDocument();
    await page.preferencesLoaded();
    expect(helpButton()).toBeNull();
  });

  it('brings back the markers of its own region only', async () => {
    answerPreferences({
      enabled: true,
      dismissed: ['hub.account.email', 'hub.account.phone'],
    });
    const ui = userEvent.setup();
    renderPage(
      <>
        {EMAIL}
        <GuideRevealRegion page="/settings/account">
          <GuideHelpButton />
          {PHONE}
        </GuideRevealRegion>
      </>
    );
    const [pageButton, windowButton] = await screen.findAllByRole('button', {
      name: en.help.show,
    });

    await ui.click(windowButton);
    expect(await screen.findByRole('button', PHONE_MARKER)).toBeInTheDocument();
    expect(screen.queryByRole('button', EMAIL_MARKER)).toBeNull();
    await ui.click(windowButton);

    await ui.click(pageButton);
    expect(await screen.findByRole('button', EMAIL_MARKER)).toBeInTheDocument();
    expect(screen.queryByRole('button', PHONE_MARKER)).toBeNull();
  });

  it('does not show when the guide is turned off', async () => {
    answerPreferences({});
    const page = renderPage(EMAIL);
    // Loading hides the button too, so wait for the loaded choice itself.
    await page.preferencesLoaded();
    expect(helpButton()).toBeNull();
  });
});
