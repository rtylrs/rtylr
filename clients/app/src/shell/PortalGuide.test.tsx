import path from 'node:path';
import type { ReactNode } from 'react';
import { act, cleanup, render, screen, waitFor } from '@testing-library/react';
import { QueryClient, QueryClientProvider } from '@tanstack/react-query';
import { useGuide, type GuideContextValue } from '@voxire/guide';
import userEvent from '@testing-library/user-event';
import { afterEach, beforeAll, beforeEach, describe, expect, it, vi } from 'vitest';
import { initTestI18nFrom } from '../../test/i18nTestInstance';
import en from '../locales/en/guide.json';
import { useUserStore } from '../shared/stores/userStore';
import { GuideHelpButton } from './GuideHelpButton';
import { guidePreferencesKey, portalGuideClient } from './guidePreferences';
import { PortalGuide, useGuideReveal } from './PortalGuide';

const location = vi.hoisted(() => ({ pathname: '/team' }));
vi.mock('@tanstack/react-router', () => ({
  useRouterState: ({ select }: { select: (state: { location: { pathname: string } }) => string }) =>
    select({ location }),
}));

let guide: GuideContextValue | null = null;
let reveal: ReturnType<typeof useGuideReveal> = null;
function Probe() {
  guide = useGuide();
  reveal = useGuideReveal();
  return null;
}

function renderGuide(children: ReactNode = null) {
  const client = new QueryClient({ defaultOptions: { queries: { retry: false } } });
  const tree = () => (
    <QueryClientProvider client={client}>
      <PortalGuide>
        <Probe />
        {children}
      </PortalGuide>
    </QueryClientProvider>
  );
  const view = render(tree());
  return { client, navigate: () => view.rerender(tree()) };
}

beforeAll(() => initTestI18nFrom(path.resolve(import.meta.dirname, '../locales')));
beforeEach(() => {
  location.pathname = '/team';
  useUserStore.setState({ user: { id: 7 } });
  vi.spyOn(portalGuideClient, 'getGuidePreferences').mockResolvedValue({
    guide: { enabled: true, dismissed: ['flow.board'] },
  });
});
afterEach(() => {
  cleanup();
  vi.restoreAllMocks();
  guide = null;
  reveal = null;
});

describe('PortalGuide', () => {
  it('passes enabled false until preferences have loaded', async () => {
    renderGuide();
    expect(guide).toMatchObject({ enabled: false, revealAll: false, language: 'en' });
    expect(guide?.dismissed.size).toBe(0);

    await waitFor(() => expect(guide?.enabled).toBe(true));
    expect(guide?.dismissed).toEqual(new Set(['flow.board']));
  });

  it('dismiss sends { dismiss: [id] } and restore sends { restore: [id] }', async () => {
    const post = vi
      .spyOn(portalGuideClient, 'saveGuidePreferences')
      .mockResolvedValueOnce({ guide: { enabled: true, dismissed: ['crm.deal', 'flow.board'] } })
      .mockResolvedValueOnce({ guide: { enabled: true, dismissed: ['flow.board'] } });
    renderGuide();
    await waitFor(() => expect(guide?.enabled).toBe(true));

    act(() => guide?.dismiss('crm.deal'));
    await waitFor(() => expect(guide?.dismissed.has('crm.deal')).toBe(true));
    act(() => guide?.restore('crm.deal'));
    await waitFor(() => expect(guide?.dismissed.has('crm.deal')).toBe(false));

    await waitFor(() => expect(post).toHaveBeenCalledTimes(2));
    expect(post.mock.calls).toEqual([[{ dismiss: ['crm.deal'] }], [{ restore: ['crm.deal'] }]]);
  });

  it('revealAll turns off when the route changes', async () => {
    const view = renderGuide();
    await waitFor(() => expect(guide?.enabled).toBe(true));
    act(() => reveal?.toggle());
    expect(guide?.revealAll).toBe(true);
    view.navigate();
    expect(guide?.revealAll).toBe(true);

    location.pathname = '/billing';
    view.navigate();
    expect(guide?.revealAll).toBe(false);

    location.pathname = '/team';
    view.navigate();
    expect(guide?.revealAll).toBe(false);
  });

  it('revealAll stays on when settings open over the page', async () => {
    const view = renderGuide();
    await waitFor(() => expect(guide?.enabled).toBe(true));
    act(() => reveal?.toggle());

    // A settings link passes through its own path, then returns to the page.
    for (const pathname of ['/settings/account', '/team']) {
      location.pathname = pathname;
      view.navigate();
      expect(guide?.revealAll).toBe(true);
    }
  });

  it('revealAll turns off when settings lead to a different page', async () => {
    const view = renderGuide();
    await waitFor(() => expect(guide?.enabled).toBe(true));
    act(() => reveal?.toggle());

    location.pathname = '/settings/account';
    view.navigate();
    expect(guide?.revealAll).toBe(true);

    location.pathname = '/billing';
    view.navigate();
    expect(guide?.revealAll).toBe(false);
  });

  it('keeps the same context value when the shell renders again', async () => {
    const view = renderGuide();
    await waitFor(() => expect(guide?.enabled).toBe(true));
    const before = guide;
    view.navigate();
    expect(guide).toBe(before);
  });
});

describe('GuideHelpButton', () => {
  it('the Help button toggles revealAll and switches its label', async () => {
    const ui = userEvent.setup();
    renderGuide(<GuideHelpButton />);
    const button = await screen.findByRole('button', { name: en.help.show });

    await ui.click(button);
    expect(guide?.revealAll).toBe(true);
    expect(button).toHaveAccessibleName(en.help.hide);

    await ui.click(button);
    expect(guide?.revealAll).toBe(false);
    expect(button).toHaveAccessibleName(en.help.show);
  });

  it('the Help button is not rendered when the guide is turned off', async () => {
    vi.mocked(portalGuideClient.getGuidePreferences).mockResolvedValue({ guide: {} });
    const { client } = renderGuide(<GuideHelpButton />);
    // Loading hides the button too, so wait for the loaded choice itself.
    await waitFor(() =>
      expect(client.getQueryData([...guidePreferencesKey, 7])).toMatchObject({ enabled: false })
    );
    expect(screen.queryByRole('button')).toBeNull();
  });
});
