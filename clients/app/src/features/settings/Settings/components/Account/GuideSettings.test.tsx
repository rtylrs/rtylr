import path from 'node:path';
import { cleanup, render, screen, waitFor } from '@testing-library/react';
import userEvent from '@testing-library/user-event';
import { QueryClient, QueryClientProvider } from '@tanstack/react-query';
import { toast } from 'sonner';
import { afterEach, beforeAll, beforeEach, describe, expect, it, vi } from 'vitest';
import { initTestI18nFrom } from '../../../../../../test/i18nTestInstance';
import en from '../../../../../locales/en/guide.json';
import { useUserStore } from '../../../../../shared/stores/userStore';
import { portalGuideClient } from '../../../../../shell/guidePreferences';
import GuideSettings from './GuideSettings';

type Answer = Awaited<ReturnType<typeof portalGuideClient.saveGuidePreferences>>;

function renderSettings() {
  const client = new QueryClient({ defaultOptions: { queries: { retry: false } } });
  render(
    <QueryClientProvider client={client}>
      <GuideSettings />
    </QueryClientProvider>
  );
}

const enabledSwitch = () => screen.getByRole('switch', { name: en.settings.enabled });
const restoreButton = () => screen.getByRole('button', { name: en.settings.restoreAll });

async function renderLoaded() {
  renderSettings();
  await waitFor(() => expect(enabledSwitch()).toBeEnabled());
}

beforeAll(() => initTestI18nFrom(path.resolve(import.meta.dirname, '../../../../../locales')));
beforeEach(() => {
  useUserStore.setState({ user: { id: 7 } });
  vi.spyOn(portalGuideClient, 'getGuidePreferences').mockResolvedValue({
    guide: { enabled: true, dismissed: ['flow.board'] },
  });
  vi.spyOn(portalGuideClient, 'saveGuidePreferences').mockResolvedValue({
    guide: { enabled: true },
  });
  vi.spyOn(toast, 'success');
  vi.spyOn(toast, 'error');
});
afterEach(() => {
  cleanup();
  vi.restoreAllMocks();
});

describe('GuideSettings', () => {
  it('shows the card with its title and description', async () => {
    await renderLoaded();
    expect(screen.getByText(en.settings.title)).toBeInTheDocument();
    expect(screen.getByText(en.settings.description)).toBeInTheDocument();
  });

  it('keeps both controls disabled while preferences are loading', () => {
    vi.mocked(portalGuideClient.getGuidePreferences).mockReturnValue(new Promise(() => {}));
    renderSettings();
    expect(enabledSwitch()).toBeDisabled();
    expect(restoreButton()).toBeDisabled();
  });

  it('shows the switch on when preferences say enabled', async () => {
    await renderLoaded();
    expect(enabledSwitch()).toBeChecked();
  });

  it('saves { enabled: false } when the switch is turned off', async () => {
    vi.mocked(portalGuideClient.saveGuidePreferences).mockResolvedValue({ guide: {} });
    await renderLoaded();
    await userEvent.click(enabledSwitch());
    await waitFor(() => expect(enabledSwitch()).not.toBeChecked());
    expect(vi.mocked(portalGuideClient.saveGuidePreferences).mock.calls).toEqual([
      [{ enabled: false }],
    ]);
  });

  it('saves { restoreAll: true } and shows the restored message once saved', async () => {
    let answer: (value: Answer) => void = () => {};
    vi.mocked(portalGuideClient.saveGuidePreferences).mockReturnValue(
      new Promise((resolve) => {
        answer = resolve;
      })
    );
    await renderLoaded();
    await userEvent.click(restoreButton());
    await waitFor(() =>
      expect(portalGuideClient.saveGuidePreferences).toHaveBeenCalledWith({ restoreAll: true })
    );
    expect(toast.success).not.toHaveBeenCalled();

    answer({ guide: { enabled: true } });
    await waitFor(() => expect(toast.success).toHaveBeenCalledWith(en.settings.restored));
  });

  it('still shows the restored message when the switch is used before the answer', async () => {
    let answer: (value: Answer) => void = () => {};
    vi.mocked(portalGuideClient.saveGuidePreferences).mockReturnValueOnce(
      new Promise((resolve) => {
        answer = resolve;
      })
    );
    await renderLoaded();
    await userEvent.click(restoreButton());
    await userEvent.click(enabledSwitch());

    answer({ guide: { enabled: true } });
    await waitFor(() => expect(toast.success).toHaveBeenCalledWith(en.settings.restored));
    await waitFor(() => expect(portalGuideClient.saveGuidePreferences).toHaveBeenCalledTimes(2));
  });

  it('shows no restored message when the restore fails', async () => {
    vi.mocked(portalGuideClient.saveGuidePreferences).mockRejectedValue(new Error('offline'));
    await renderLoaded();
    await userEvent.click(restoreButton());
    await waitFor(() => expect(toast.error).toHaveBeenCalledWith(en.saveFailed));
    expect(toast.success).not.toHaveBeenCalled();
    await waitFor(() => expect(restoreButton()).toBeEnabled());
  });

  it('disables the restore button when nothing is dismissed', async () => {
    vi.mocked(portalGuideClient.getGuidePreferences).mockResolvedValue({
      guide: { enabled: true },
    });
    await renderLoaded();
    expect(restoreButton()).toBeDisabled();
  });
});
