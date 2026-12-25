import type { ReactElement } from 'react';
import { beforeEach, describe, expect, it, vi } from 'vitest';
import { fireEvent, render, screen, waitFor } from '@testing-library/react';
import { QueryClient, QueryClientProvider } from '@tanstack/react-query';
import { initTestI18n } from '../testing/i18n';

const api = vi.hoisted(() => ({
  project: vi.fn(),
  task: vi.fn(),
  switchBusiness: vi.fn(),
  switchWorkspace: vi.fn(),
  toast: vi.fn(),
}));
vi.mock('../lib/clients', () => ({
  projectV2: { getProjectBusiness: api.project },
  taskV2: { getTaskBusiness: api.task },
}));
vi.mock('../../../../shared/lib/clients', () => ({
  businessClient: {},
  userClient: { switchBusiness: api.switchBusiness },
}));
vi.mock('../../../../shared/services/workspaceSession', () => ({
  switchPortalWorkspace: api.switchWorkspace,
}));
vi.mock('sonner', () => ({ toast: { error: api.toast } }));
vi.mock('../stores/userStore', () => ({
  useUserStore: (selector: (state: unknown) => unknown) =>
    selector({ user: { id: 1, businessName: 'Two Shots Coffee' } }),
}));

import { ItemNotHere } from './ItemNotHere';
import { ProjectUnavailable } from './ProjectUnavailable';

const refused = (statusCode: number): Error => Object.assign(new Error('refused'), { statusCode });
const show = (ui: ReactElement) =>
  render(
    <QueryClientProvider
      client={new QueryClient({ defaultOptions: { queries: { retry: false } } })}
    >
      {ui}
    </QueryClientProvider>
  );
const board = (state: { isLoading?: boolean; loadFailed?: boolean; onRetry?: () => void } = {}) =>
  show(
    <ProjectUnavailable
      projectId="8"
      isLoading={state.isLoading ?? false}
      loadFailed={state.loadFailed ?? false}
      onRetry={state.onRetry ?? vi.fn()}
    />
  );
// Names are wrapped in direction isolates, which are not visible.
const text = (): string => (document.body.textContent ?? '').replace(/[\u2068\u2069]/g, '');

beforeEach(async () => {
  await initTestI18n();
  vi.clearAllMocks();
  api.project.mockResolvedValue({ businessId: '1', businessName: 'Voxire' });
  api.task.mockResolvedValue({ businessId: '1', businessName: 'Voxire' });
  api.switchBusiness.mockResolvedValue({ token: 'new-token' });
});

describe('a project the active business does not have', () => {
  it('names the business it is in and switches there only on the button', async () => {
    board();
    const button = await screen.findByRole('button', { name: /Switch to .*Voxire/ });
    expect(text()).toContain('This board is in Voxire.');
    expect(text()).toContain("You're in Two Shots Coffee.");
    expect(api.project).toHaveBeenCalledWith({ id: '8' });
    expect(api.switchBusiness).not.toHaveBeenCalled();

    fireEvent.click(button);
    await waitFor(() => expect(api.switchWorkspace).toHaveBeenCalledWith('new-token'));
    expect(api.switchBusiness).toHaveBeenCalledWith(expect.objectContaining({ businessId: '1' }));
  });

  it.each([403, 404])('says it was not found when the server answers %i', async (status) => {
    api.project.mockRejectedValue(refused(status));
    board();
    expect(await screen.findByText('Project not found.')).toBeInTheDocument();
    expect(screen.queryByRole('button')).toBeNull();
    expect(text()).not.toContain('Voxire');
  });

  it('offers a retry when the lookup itself fails', async () => {
    api.project.mockRejectedValueOnce(refused(500));
    board();
    fireEvent.click(await screen.findByRole('button', { name: 'Try again' }));
    expect(await screen.findByRole('button', { name: /Switch to/ })).toBeInTheDocument();
  });

  it('keeps the page and says so when the switch fails', async () => {
    api.switchBusiness.mockRejectedValue(refused(500));
    board();
    fireEvent.click(await screen.findByRole('button', { name: /Switch to/ }));
    await waitFor(() => expect(api.toast).toHaveBeenCalledTimes(1));
    expect(api.switchWorkspace).not.toHaveBeenCalled();
  });

  it('looks nowhere else while loading or after a failed load', () => {
    const { unmount } = board({ isLoading: true });
    expect(screen.getByText('Loading project…')).toBeInTheDocument();
    unmount();

    const onRetry = vi.fn();
    board({ loadFailed: true, onRetry });
    fireEvent.click(screen.getByRole('button', { name: 'Try again' }));
    expect(onRetry).toHaveBeenCalledTimes(1);
    expect(api.project).not.toHaveBeenCalled();
  });
});

describe('a link to a task the active business does not have', () => {
  it('names the business it is in', async () => {
    show(<ItemNotHere item="task" id="21" />);
    await screen.findByRole('button', { name: /Switch to .*Voxire/ });
    expect(text()).toContain('This task is in Voxire.');
    expect(api.task).toHaveBeenCalledWith({ id: '21' });
  });

  it('says it was not found otherwise', async () => {
    api.task.mockRejectedValue(refused(404));
    show(<ItemNotHere item="task" id="21" />);
    expect(await screen.findByText('Task not found.')).toBeInTheDocument();
  });
});
