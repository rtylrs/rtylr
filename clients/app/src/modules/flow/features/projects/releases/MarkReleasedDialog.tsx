import React, { useEffect, useId, useMemo, useState } from 'react';
import { useTranslation } from 'react-i18next';
import {
  Dialog,
  DialogContent,
  DialogDescription,
  DialogFooter,
  DialogHeader,
  DialogTitle,
} from '../../../../../shared/components/ui/dialog';
import { Button } from '../../../../../shared/components/ui/button';
import type { ApiTask } from '../../../shared/services/flowApi';
import TaskTypeIcon from '../../../shared/components/TaskTypeIcon';
import { toTaskType } from '../../../shared/lib/taskHierarchy';
import { useCreateRelease } from '../useReleases';

/**
 * "Mark released" (T-378): name the version and tick the tasks that shipped.
 * Only tasks no release has shipped yet are offered, done ones first and
 * ticked.
 */
const MarkReleasedDialog = ({
  open,
  onOpenChange,
  projectId,
  tasks,
}: {
  open: boolean;
  onOpenChange: (open: boolean) => void;
  projectId: string;
  tasks: ApiTask[];
}): React.JSX.Element => {
  const { t } = useTranslation();
  const versionId = useId();
  const createRelease = useCreateRelease(projectId);
  const candidates = useMemo(
    () =>
      tasks
        .filter((task) => !task.releasedVersion && task.status !== 'cancelled' && !task.archived)
        .sort((a, b) => Number(b.status === 'done') - Number(a.status === 'done')),
    [tasks]
  );
  const [version, setVersion] = useState('');
  const [selected, setSelected] = useState<Set<string>>(new Set());

  useEffect(() => {
    if (!open) return;
    setVersion('');
    setSelected(
      new Set(candidates.filter((task) => task.status === 'done').map((task) => String(task.id)))
    );
    // Reset each time the dialog opens, not when the task list refetches.
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [open]);

  const toggle = (id: string) =>
    setSelected((prev) => {
      const next = new Set(prev);
      if (next.has(id)) next.delete(id);
      else next.add(id);
      return next;
    });

  const canSubmit = version.trim().length > 0 && selected.size > 0 && !createRelease.isPending;

  return (
    <Dialog open={open} onOpenChange={onOpenChange}>
      <DialogContent className="max-w-lg">
        <DialogHeader>
          <DialogTitle>{t('flow.releases.markTitle')}</DialogTitle>
          <DialogDescription>{t('flow.releases.markDescription')}</DialogDescription>
        </DialogHeader>
        <form
          onSubmit={(e) => {
            e.preventDefault();
            if (!canSubmit) return;
            createRelease.mutate(
              { version: version.trim(), taskIds: [...selected] },
              { onSuccess: () => onOpenChange(false) }
            );
          }}
        >
          <div className="space-y-3 px-6">
            <div>
              <label
                htmlFor={versionId}
                className="mb-1 block text-flow-meta font-medium"
                style={{ color: 'var(--flow-text)' }}
              >
                {t('flow.releases.version')}
              </label>
              <input
                id={versionId}
                value={version}
                onChange={(e) => setVersion(e.target.value)}
                maxLength={100}
                placeholder="v1.4"
                className="w-full rounded-md px-3 py-1.5 text-flow-body"
                style={{
                  background: 'var(--flow-input-bg)',
                  border: '1px solid var(--flow-border-control)',
                  color: 'var(--flow-text)',
                }}
              />
            </div>
            <fieldset>
              <legend
                className="mb-1 text-flow-meta font-medium"
                style={{ color: 'var(--flow-text)' }}
              >
                {t('flow.releases.tasksShipped', { count: selected.size })}
              </legend>
              {candidates.length === 0 ? (
                <p className="text-flow-meta" style={{ color: 'var(--flow-text-dim)' }}>
                  {t('flow.releases.nothingToRelease')}
                </p>
              ) : (
                <ul
                  className="max-h-64 space-y-0.5 overflow-y-auto rounded-md p-1"
                  style={{ border: '1px solid var(--flow-border)' }}
                >
                  {candidates.map((task) => {
                    const id = String(task.id);
                    return (
                      <li key={id}>
                        <label className="flex cursor-pointer items-center gap-2 rounded-sm px-2 py-1 text-flow-meta hover:bg-[var(--flow-hover)]">
                          <input
                            type="checkbox"
                            checked={selected.has(id)}
                            onChange={() => toggle(id)}
                          />
                          <TaskTypeIcon type={toTaskType(task.taskType)} />
                          <span
                            className="font-mono"
                            style={{ color: 'var(--flow-text-dim)' }}
                            dir="ltr"
                          >
                            {task.identifier ?? `T-${id}`}
                          </span>
                          <span
                            className="min-w-0 flex-1 truncate"
                            style={{ color: 'var(--flow-text)' }}
                          >
                            {task.title}
                          </span>
                          {task.status === 'done' && (
                            <span style={{ color: 'var(--color-success)' }}>
                              {t('flow.releases.done')}
                            </span>
                          )}
                        </label>
                      </li>
                    );
                  })}
                </ul>
              )}
            </fieldset>
          </div>
          <DialogFooter>
            <Button type="button" variant="outline" onClick={() => onOpenChange(false)}>
              {t('flowCommon.cancel')}
            </Button>
            <Button type="submit" disabled={!canSubmit}>
              {createRelease.isPending ? t('flowCommon.saving') : t('flow.releases.markSubmit')}
            </Button>
          </DialogFooter>
        </form>
      </DialogContent>
    </Dialog>
  );
};

export default MarkReleasedDialog;
