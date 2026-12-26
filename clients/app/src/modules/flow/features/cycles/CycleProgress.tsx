import React from 'react';
import { Link } from '@tanstack/react-router';
import { useTranslation } from 'react-i18next';
import { ArrowRight } from 'lucide-react';
import type { ApiCycle } from '../../shared/services/flowApi';
import { formatShortDate } from '../../shared/lib/utils';
import { SummaryCard } from '../projects/components/ProjectSummaryCards';
import { useCycles } from './useCycles';
import { cyclePercent, isCurrentCycle } from './cycleModel';
import { todayIso } from '../../shared/lib/dateUtils';
import { useTasks } from '../tasks/useTasks';
import { useProjectStatuses } from '../projects/useStatuses';
import { taskBucket } from '../projects/backlog/backlogModel';
import { apiTaskToTask } from '../../shared/lib/taskMapper';
import type { Task } from '../../shared/stores/flowStore';

export function CycleProgress({ cycle, projectId }: { cycle: ApiCycle; projectId: string }) {
  const { data: tasks = [] } = useTasks({ projectId });
  const { data: statuses = [] } = useProjectStatuses(projectId);
  const byId = new Map(statuses.map((status) => [status.id, status]));
  const open = tasks
    .filter((task) => task.cycleId === cycle.id && !task.archived && task.completedSubtasks)
    .map(apiTaskToTask)
    .filter((task) => {
      const bucket = taskBucket(task, byId);
      return bucket !== 'done' && bucket !== 'cancelled';
    });
  return <CycleProgressBar cycle={cycle} open={open} />;
}

/** "3 of 8 tasks done", the percentage and a bar. */
export const CycleProgressBar: React.FC<{ cycle: ApiCycle; open: Task[] }> = ({ cycle, open }) => {
  const { t } = useTranslation();
  const percent = cyclePercent(cycle, open);
  return (
    <div>
      <div className="flex items-center justify-between mb-1.5">
        <span className="text-flow-meta" style={{ color: 'var(--flow-text-muted)' }}>
          {t('flow.cycles.taskCount', { done: cycle.completed, total: cycle.scope })}
        </span>
        <span className="text-flow-meta font-semibold" style={{ color: 'var(--flow-text)' }}>
          {percent}%
        </span>
      </div>
      <div
        className="h-2 rounded-full overflow-hidden"
        style={{ background: 'var(--flow-hover)' }}
        role="progressbar"
        aria-valuemin={0}
        aria-valuemax={100}
        aria-valuenow={percent}
        aria-label={t('flow.cycles.detail.progress')}
      >
        <div
          className="h-full rounded-full"
          style={{ width: `${percent}%`, background: 'var(--flow-action-bg)' }}
        />
      </div>
    </div>
  );
};

/** The project's active cycle and its progress, linking to its page. Nothing when none is active. */
export const ActiveCycleCard: React.FC<{ projectId: string }> = ({ projectId }) => {
  const { t, i18n } = useTranslation();
  const { data: cycles = [] } = useCycles(projectId || undefined);
  const active = cycles.find((c) => isCurrentCycle(c, todayIso()));
  if (!active) return null;
  return (
    <SummaryCard title={t('flow.cycles.activeCycle')}>
      <div className="space-y-3">
        <div className="flex flex-wrap items-center justify-between gap-2">
          <Link
            to="/flow/cycles/$cycleId"
            params={{ cycleId: active.id }}
            className="flow-focus text-flow-body font-semibold hover:underline"
            style={{ color: 'var(--flow-text)' }}
          >
            {active.name}
          </Link>
          <span
            className="flex items-center gap-2 text-flow-meta"
            style={{ color: 'var(--flow-text-muted)' }}
          >
            {formatShortDate(active.startDate, i18n.language)}
            <ArrowRight size={10} className="rtl:rotate-180" aria-hidden />
            {formatShortDate(active.endDate, i18n.language)}
          </span>
        </div>
        <CycleProgress cycle={active} projectId={projectId} />
      </div>
    </SummaryCard>
  );
};
