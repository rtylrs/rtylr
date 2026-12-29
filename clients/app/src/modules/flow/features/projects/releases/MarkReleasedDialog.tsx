import { GuideBeside } from '../../../../../shared/components/GuideBeside';
import React, { useId, useMemo, useState } from 'react';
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
import { MAX_RELEASE_TASKS, useCreateRelease } from '../useReleases';

interface MarkReleasedDialogProps {
  open: boolean;
  onOpenChange: (open: boolean) => void;
  projectId: string;
  tasks: ApiTask[];
}

/**
 * "Mark released" (T-378): name the version and tick the tasks that shipped.
 * Only tasks no release has shipped yet are offered, done ones first. Nothing
 * is ticked for you: on a first use every task ever finished would be, and a
 * release is for what shipped this time.
 */
const MarkReleasedDialog = ({
  open,
  onOpenChange,
  ...body
}: MarkReleasedDialogProps): React.JSX.Element => {
  const { t } = useTranslation();
  return (
    <Dialog open={open} onOpenChange={onOpenChange}>
      <DialogContent className="max-w-lg">
        <DialogHeader>
          <GuideBeside guide="flow.releases.mark" className="gap-4 pe-3.5">
            <DialogTitle>{t('flow.releases.markTitle')}</DialogTitle>
          </GuideBeside>
          <DialogDescription>{t('flow.releases.markDescription')}</DialogDescription>
        </DialogHeader>
        {/* Mounted per opening, so every opening starts empty. */}
        {open && <MarkReleasedForm {...body} onDone={() => onOpenChange(false)} />}
      </DialogContent>
    </Dialog>
  );
};

const MarkReleasedForm = ({
  projectId,
  tasks,
  onDone,
}: Omit<MarkReleasedDialogProps, 'open' | 'onOpenChange'> & { onDone: () => void }) => {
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
  const full = selected.size >= MAX_RELEASE_TASKS;

  const toggle = (id: string) =>
    setSelected((prev) => {
      const next = new Set(prev);
      if (next.has(id)) next.delete(id);
      else if (next.size < MAX_RELEASE_TASKS) next.add(id);
      return next;
    });

  const canSubmit = version.trim().length > 0 && selected.size > 0 && !createRelease.isPending;

  return (
    <form
      onSubmit={(e) => {
        e.preventDefault();
        if (!canSubmit) return;
        createRelease.mutate(
          { version: version.trim(), taskIds: [...selected] },
          { onSuccess: onDone }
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
          <legend className="mb-1 text-flow-meta font-medium" style={{ color: 'var(--flow-text)' }}>
            {t('flow.releases.tasksShipped', { count: selected.size })}
          </legend>
          {full && (
            <p className="mb-1 text-flow-meta" style={{ color: 'var(--flow-warn-fg)' }}>
              {t('flow.releases.tooMany', { count: MAX_RELEASE_TASKS })}
            </p>
          )}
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
                const checked = selected.has(id);
                return (
                  <li key={id}>
                    <label className="flex cursor-pointer items-center gap-2 rounded-sm px-2 py-1 text-flow-meta hover:bg-[var(--flow-hover)]">
                      <input
                        type="checkbox"
                        checked={checked}
                        disabled={full && !checked}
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
        <Button type="button" variant="outline" onClick={onDone}>
          {t('flowCommon.cancel')}
        </Button>
        <Button type="submit" disabled={!canSubmit}>
          {createRelease.isPending ? t('flowCommon.saving') : t('flow.releases.markSubmit')}
        </Button>
      </DialogFooter>
    </form>
  );
};

export default MarkReleasedDialog;
