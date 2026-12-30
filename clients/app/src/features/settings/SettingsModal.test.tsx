import path from 'node:path';
import type { ReactNode } from 'react';
import { act, fireEvent, render, screen, within } from '@testing-library/react';
import userEvent from '@testing-library/user-event';
import { QueryClient, QueryClientProvider } from '@tanstack/react-query';
import { afterEach, beforeAll, beforeEach, describe, expect, it, vi } from 'vitest';
import {
  createMemoryHistory,
  createRootRoute,
  createRoute,
  createRouter,
  RouterProvider,
} from '@tanstack/react-router';
import { initTestI18nFrom } from '../../../test/i18nTestInstance';
import { createEffectiveAccess } from '../../../test/effectiveAccess';
import guideText from '../../locales/en/guide.json';
import { securityClient } from '../../shared/lib/clients';
import { useUserStore } from '../../shared/stores/userStore';
import { GuideHelpButton } from '../../shell/GuideHelpButton';
import { portalGuideClient } from '../../shell/guidePreferences';
import { PortalGuide } from '../../shell/PortalGuide';
import SettingsModal from './SettingsModal';
import { useSettingsModalStore } from './settingsModalStore';

vi.mock('../../modules/flow/features/settings/FlowSettings', () => ({
  default: () => <h1>Notification preferences</h1>,
}));
vi.mock('../../shared/hooks/queries/useAddons', () => ({
  useAddons: () => ({ data: [] }),
  isAddonEnabled: () => false,
}));

const locales = path.resolve(import.meta.dirname, '../../locales');

// The page behind the modal: a minimal app router with one page.
async function renderOverPage(Page: () => ReactNode = () => <SettingsModal />) {
  const root = createRootRoute({ component: Page });
  const home = createRoute({ getParentRoute: () => root, path: '/', component: () => null });
  const team = createRoute({ getParentRoute: () => root, path: '/team', component: () => null });
  const app = createRouter({
    routeTree: root.addChildren([home, team]),
    history: createMemoryHistory({ initialEntries: ['/'] }),
  });
  await app.load();
  render(<RouterProvider router={app} />);
  return app;
}

describe('SettingsModal', () => {
  beforeEach(async () => {
    await initTestI18nFrom(locales);
    useUserStore.setState({
      user: { effectiveAccess: createEffectiveAccess('flow', { isOwner: true }) },
    });
    useSettingsModalStore.setState({ path: null });
  });

  it('renders the requested settings section in a dialog over the page', async () => {
    const app = await renderOverPage();
    act(() => useSettingsModalStore.getState().open('/settings/flow?section=time'));

    const dialog = await screen.findByRole('dialog');
    expect(await screen.findByRole('heading', { name: 'Notification preferences' })).toBeVisible();
    expect(dialog).toContainElement(
      screen.getByRole('heading', { name: 'Notification preferences' })
    );
    expect(app.state.location.pathname).toBe('/');
  });

  it('moves focus to the main content when closed', async () => {
    render(<main id="main-content" tabIndex={-1} />);
    await renderOverPage();
    act(() => useSettingsModalStore.getState().open('/settings/flow'));
    await screen.findByRole('dialog');
    expect(screen.getByRole('button', { name: 'Close dialog' })).toHaveFocus();

    await userEvent.keyboard('{Escape}');

    await vi.waitFor(() => expect(screen.getByRole('main')).toHaveFocus());
    expect(screen.queryByRole('dialog')).toBeNull();
  });

  it('closes and hands non-settings locations to the app router', async () => {
    const app = await renderOverPage();
    act(() => useSettingsModalStore.getState().open('/team'));

    await vi.waitFor(() => expect(useSettingsModalStore.getState().path).toBeNull());
    await vi.waitFor(() => expect(app.state.location.pathname).toBe('/team'));
    expect(screen.queryByRole('dialog')).toBeNull();
  });
});

describe('the Help button in Settings', () => {
  const showHelp = { name: guideText.help.show };
  const emailMarker = { name: 'Help: Email' };

  // As in the portal shell: a top bar behind the window, both inside the guide.
  async function openAccount(guide: { enabled?: boolean; dismissed?: string[] }) {
    vi.spyOn(portalGuideClient, 'getGuidePreferences').mockResolvedValue({ guide });
    const client = new QueryClient({ defaultOptions: { queries: { retry: false } } });
    await renderOverPage(() => (
      <QueryClientProvider client={client}>
        <PortalGuide>
          <header data-testid="top-bar">
            <GuideHelpButton />
          </header>
          <SettingsModal />
        </PortalGuide>
      </QueryClientProvider>
    ));
    act(() => useSettingsModalStore.getState().open('/settings/account'));
    const dialog = within(await screen.findByRole('dialog'));
    // The section is loaded on demand.
    await dialog.findByRole('heading', { level: 1 }, { timeout: 15_000 });
    return dialog;
  }

  // The first load of the section takes minutes on a laptop busy with builds, and
  // would count into the first test that opens it.
  beforeAll(async () => {
    await import('./Settings/components/Account');
  }, 600_000);
  beforeEach(async () => {
    await initTestI18nFrom(locales);
    useUserStore.setState({
      user: { id: 7, effectiveAccess: createEffectiveAccess('flow', { isOwner: true }) },
    });
    useSettingsModalStore.setState({ path: null });
    vi.spyOn(securityClient, 'loginHistory').mockResolvedValue({ history: [] });
  });
  afterEach(() => vi.restoreAllMocks());

  it('brings back a dismissed marker with the keyboard, and not behind the window', async () => {
    const ui = userEvent.setup();
    const dialog = await openAccount({ enabled: true, dismissed: ['hub.account.email'] });
    const button = await dialog.findByRole('button', showHelp);
    expect(dialog.queryByRole('button', emailMarker)).toBeNull();
    expect(
      within(screen.getByTestId('top-bar')).queryByRole('button', { hidden: true })
    ).toBeNull();

    act(() => button.focus());
    await ui.keyboard('{Enter}');
    expect(await dialog.findByRole('button', emailMarker)).toBeInTheDocument();
    expect(button).toHaveAccessibleName(guideText.help.hide);
    expect(button).toHaveFocus();
  }, 20_000);

  it('leaves with the section that has markers, and starts again when it is back', async () => {
    const ui = userEvent.setup();
    const dialog = await openAccount({ enabled: true, dismissed: ['hub.account.email'] });
    await ui.click(await dialog.findByRole('button', showHelp));

    await ui.click(dialog.getByRole('link', { name: 'Work' }));
    await dialog.findByRole('heading', { name: 'Notification preferences' });
    expect(dialog.queryByRole('button', showHelp)).toBeNull();
    expect(dialog.queryByRole('button', { name: guideText.help.hide })).toBeNull();

    await ui.click(dialog.getByRole('link', { name: 'Account' }));
    expect(await dialog.findByRole('button', showHelp)).toBeInTheDocument();
    expect(dialog.queryByRole('button', emailMarker)).toBeNull();
  }, 20_000);

  it('leaves the keyboard in the window when it is removed while focused', async () => {
    const dialog = await openAccount({ enabled: true });
    const button = await dialog.findByRole('button', showHelp);
    act(() => button.focus());
    expect(button).toHaveFocus();

    // Unlike a user click, this leaves focus on the Help button.
    fireEvent.click(dialog.getByRole('link', { name: 'Work' }));
    await dialog.findByRole('heading', { name: 'Notification preferences' });
    expect(button).not.toBeInTheDocument();

    const settings = screen.getByRole('dialog');
    await vi.waitFor(() => expect(settings.contains(document.activeElement)).toBe(true));
  }, 20_000);

  it('does not show when the guide is turned off', async () => {
    const dialog = await openAccount({ dismissed: ['hub.account.email'] });
    const guideSwitch = await dialog.findByRole('switch', { name: guideText.settings.enabled });
    // Loading hides the button too, so wait for the loaded choice itself.
    await vi.waitFor(() => expect(guideSwitch).toBeEnabled());
    expect(guideSwitch).not.toBeChecked();
    expect(dialog.queryByRole('button', showHelp)).toBeNull();
  }, 20_000);
});
