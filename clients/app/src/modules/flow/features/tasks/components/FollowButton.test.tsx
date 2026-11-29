// @vitest-environment happy-dom
import React from 'react';
import { beforeEach, describe, expect, it, vi } from 'vitest';
import { act, fireEvent, render, screen, waitFor } from '@testing-library/react';
import { QueryClient, QueryClientProvider } from '@tanstack/react-query';

const taskV2 = vi.hoisted(() => ({ getTaskFollow: vi.fn(), setTaskFollow: vi.fn() }));
const toast = vi.hoisted(() => ({ success: vi.fn(), error: vi.fn() }));

vi.mock('../../../shared/lib/clients', () => ({ taskV2 }));
vi.mock('sonner', () => ({ toast }));
vi.mock('react-i18next', () => ({
  useTranslation: () => ({
    t: (key: string, values?: { count?: number }) =>
      values?.count === undefined ? key : `${key}:${values.count}`,
  }),
}));

import FollowButton from './FollowButton';

const renderButton = () => {
  const queryClient = new QueryClient({ defaultOptions: { queries: { retry: false } } });
  render(
    <QueryClientProvider client={queryClient}>
      <FollowButton taskId="42" />
    </QueryClientProvider>
  );
};

beforeEach(() => {
  vi.clearAllMocks();
  taskV2.getTaskFollow.mockResolvedValue({ following: false, followers: 2 });
});

describe('FollowButton', () => {
  it('follows the task and says what that means', async () => {
    taskV2.setTaskFollow.mockResolvedValue({ following: true, followers: 3 });
    renderButton();
    const button = await screen.findByRole('button', { pressed: false });
    expect(button).toHaveAccessibleName(
      'flow.taskDetail.follow.follow (flow.taskDetail.follow.hint:2)'
    );

    fireEvent.click(button);

    await waitFor(() =>
      expect(taskV2.setTaskFollow).toHaveBeenCalledWith({ taskId: '42', following: true })
    );
    expect(await screen.findByRole('button', { pressed: true })).toHaveTextContent('3');
    expect(toast.success).toHaveBeenCalledWith('flow.taskDetail.follow.followed');
  });

  it('unfollows a task the person follows', async () => {
    taskV2.getTaskFollow.mockResolvedValue({ following: true, followers: 1 });
    taskV2.setTaskFollow.mockResolvedValue({ following: false, followers: 0 });
    renderButton();

    fireEvent.click(await screen.findByRole('button', { pressed: true }));

    await waitFor(() =>
      expect(taskV2.setTaskFollow).toHaveBeenCalledWith({ taskId: '42', following: false })
    );
    expect(toast.success).toHaveBeenCalledWith('flow.taskDetail.follow.unfollowed');
  });

  it('shows the change at once and puts it back when the save fails', async () => {
    let reject: (reason: Error) => void = () => undefined;
    taskV2.setTaskFollow.mockReturnValue(
      new Promise((_resolve, rej) => {
        reject = rej;
      })
    );
    renderButton();

    fireEvent.click(await screen.findByRole('button', { pressed: false }));
    expect(await screen.findByRole('button', { pressed: true })).toHaveTextContent('3');

    await act(async () => reject(new Error('offline')));

    expect(await screen.findByRole('button', { pressed: false })).toHaveTextContent('2');
    expect(toast.error).toHaveBeenCalledWith('flow.taskDetail.follow.failed');
  });

  it('stays hidden when the follow state cannot be read', async () => {
    taskV2.getTaskFollow.mockRejectedValue(new Error('denied'));
    renderButton();
    await waitFor(() => expect(taskV2.getTaskFollow).toHaveBeenCalled());
    expect(screen.queryByRole('button')).not.toBeInTheDocument();
  });
});
