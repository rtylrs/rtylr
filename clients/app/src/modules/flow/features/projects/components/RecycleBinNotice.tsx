import { GuideBeside } from '../../../../../shared/components/GuideBeside';
import React from 'react';
import { Trash2 } from 'lucide-react';
import { useTranslation } from 'react-i18next';
import { formatLongDate } from '../../../shared/lib/dateUtils';
import { useRestoreProject } from '../../projects-v2/useBin';

interface RecycleBinNoticeProps {
  projectId: string;
  /** When the project is deleted for good, as the server sent it. */
  purgeAt?: string;
  canRestore: boolean;
}

/** Says that the open project is in the recycle bin, and until when. */
const RecycleBinNotice = ({
  projectId,
  purgeAt,
  canRestore,
}: RecycleBinNoticeProps): React.JSX.Element => {
  const { t, i18n } = useTranslation();
  const restore = useRestoreProject();

  return (
    <div
      role="status"
      className="flex shrink-0 flex-col gap-2 px-4 py-2.5 text-flow-meta sm:flex-row sm:items-center sm:justify-between sm:px-5"
      style={{
        background: 'var(--flow-surface)',
        borderBottom: '1px solid var(--flow-border)',
        color: 'var(--flow-text)',
      }}
    >
      <GuideBeside guide="flow.project" className="gap-4 pe-3.5">
        <p className="flex min-w-0 items-start gap-2">
          <Trash2
            size={14}
            aria-hidden="true"
            className="mt-0.5 shrink-0"
            style={{ color: 'var(--flow-warn-fg)' }}
          />
          <span>
            <strong className="font-semibold">{t('flow.bin.projectNotice')}</strong>
            {purgeAt && (
              <>
                {' '}
                {t('flow.bin.projectDeletedOn', {
                  date: formatLongDate(purgeAt.slice(0, 10), i18n.language),
                })}
              </>
            )}
            {!canRestore && <> {t('flow.bin.projectAskAdmin')}</>}
          </span>
        </p>
      </GuideBeside>
      {canRestore && (
        <GuideBeside guide="flow.project.restore" className="gap-4 pe-3.5">
          <button
            type="button"
            onClick={() => restore.mutate(projectId)}
            disabled={restore.isPending}
            className="flow-focus flex min-h-[44px] shrink-0 items-center justify-center rounded-md px-3 font-semibold transition-opacity hover:opacity-90 disabled:opacity-60 sm:min-h-8"
            style={{ background: 'var(--flow-action-bg)', color: 'var(--flow-on-accent)' }}
          >
            {t('flow.bin.restoreProject')}
          </button>
        </GuideBeside>
      )}
    </div>
  );
};

export default RecycleBinNotice;
