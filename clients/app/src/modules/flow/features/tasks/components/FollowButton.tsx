import { GuideBeside } from '../../../../../shared/components/GuideBeside';
import React from 'react';
import { Bell, BellOff } from 'lucide-react';
import { useTranslation } from 'react-i18next';
import { toast } from 'sonner';
import { useSetTaskFollow, useTaskFollow } from '../useTaskFollow';

/**
 * Follow or unfollow a task. Followers hear about comments, status,
 * reassignment and due dates; the assignee and reporter follow by default.
 */
export const FollowButton: React.FC<{ taskId: string }> = ({ taskId }) => {
  const { t } = useTranslation();
  const { data } = useTaskFollow(taskId);
  const setFollow = useSetTaskFollow(taskId);
  if (!data) return null;
  const { following, followers } = data;
  const label = following
    ? t('flow.taskDetail.follow.unfollow')
    : t('flow.taskDetail.follow.follow');
  return (
    <GuideBeside guide="flow.task.follow" className="min-h-11 gap-4 pe-3.5">
      <button
        type="button"
        aria-pressed={following}
        aria-label={`${label} (${t('flow.taskDetail.follow.hint', { count: followers })})`}
        disabled={setFollow.isPending}
        onClick={() =>
          setFollow.mutate(!following, {
            onSuccess: (state) =>
              toast.success(
                state.following
                  ? t('flow.taskDetail.follow.followed')
                  : t('flow.taskDetail.follow.unfollowed')
              ),
            onError: () => toast.error(t('flow.taskDetail.follow.failed')),
          })
        }
        className="flex h-[44px] min-w-[44px] items-center justify-center gap-1 rounded-sm px-1 text-flow-meta hover:bg-[var(--flow-hover)] disabled:opacity-40 sm:h-7 sm:min-w-0 sm:px-2"
        style={{ color: following ? 'var(--flow-text)' : 'var(--flow-text-muted)' }}
        title={t('flow.taskDetail.follow.hint', { count: followers })}
      >
        {following ? (
          <Bell size={11} aria-hidden="true" />
        ) : (
          <BellOff size={11} aria-hidden="true" />
        )}
        <span className="hidden sm:inline">{label}</span>
        <span
          className="rounded-full px-1.5 text-flow-meta"
          style={{ background: 'var(--flow-hover)', color: 'var(--flow-text-dim)' }}
          aria-hidden="true"
        >
          {followers}
        </span>
      </button>
    </GuideBeside>
  );
};

export default FollowButton;
