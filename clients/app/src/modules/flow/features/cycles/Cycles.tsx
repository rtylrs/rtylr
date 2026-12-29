import { GuideBeside } from '../../../../shared/components/GuideBeside';
import { EmptyState } from '../../../../shared/components/dash/EmptyState';
import React, { useState } from 'react';
import { withAlpha } from '../../shared/lib/colorUtils';
import { motion } from 'motion/react';
import { toast } from 'sonner';
import { useTranslation } from 'react-i18next';
import { Timer, ArrowRight, Plus } from 'lucide-react';
import { HelmetContainer } from '@voxire/components';
import { DatePicker } from '@voxire/ui';
import { useCycles, useCreateCycle } from './useCycles';
import { type ApiCycle } from '../../shared/services/flowApi';
import { formatShortDate } from '../../shared/lib/utils';
import { Link } from '@tanstack/react-router';
import CycleBadge from '../../shared/components/CycleBadge';
import { buildVelocity, endDateForLength } from './cycleModel';
import VelocityChart from './VelocityChart';
import { CycleProgress } from './CycleProgress';
import { CycleLengthPresets, fieldStyle, presetWeeks } from '../projects/backlog/CycleDialogs';
import { useProjects } from '../projects/useProjects';
import GateNotice from '../../shared/components/GateNotice';
import { hasQueryFailed } from '../../shared/lib/queryFailureUtils';
import { ListLoadFailed } from '../../shared/components/ListLoadFailed';

const NO_PROJECT_GATE_ID = 'cycles-project-gate';

const Cycles: React.FC = () => {
  const { t, i18n } = useTranslation();
  const projectsQuery = useProjects();
  const { data: projects = [] } = projectsQuery;
  const projectsLoadFailed = hasQueryFailed(projectsQuery);
  const [projectId, setProjectId] = useState('');
  const [candidate, setCandidate] = useState(0);
  const selectedProjectId = projectId || projects[candidate]?.id || projects[0]?.id || '';
  const cyclesQuery = useCycles(selectedProjectId || undefined);
  const { data: cycles = [] } = cyclesQuery;
  const loadFailed = hasQueryFailed(cyclesQuery);
  // Probe one project at a time until we find cycles. Never override a manual selection.
  const choosing =
    !projectId &&
    !loadFailed &&
    !cyclesQuery.isFetching &&
    cyclesQuery.data !== undefined &&
    Boolean(selectedProjectId);
  const searching = choosing && cycles.length === 0 && candidate + 1 < projects.length;
  React.useEffect(() => {
    if (searching) setCandidate(candidate + 1);
    else if (choosing) setProjectId(cycles.length ? selectedProjectId : (projects[0]?.id ?? ''));
  }, [searching, candidate, choosing, cycles.length, selectedProjectId, projects]);
  const isLoading =
    searching ||
    projectsQuery.isPending ||
    cyclesQuery.isLoading ||
    (Boolean(selectedProjectId) && cyclesQuery.isPending && !loadFailed);
  const createCycle = useCreateCycle();
  const [showCreate, setShowCreate] = useState(false);
  const [newName, setNewName] = useState('');
  const [newStart, setNewStart] = useState('');
  const [newEnd, setNewEnd] = useState('');
  // The preset the dates match; null for a custom length.
  const [newWeeks, setNewWeeks] = useState<number | null>(2);

  if (projectsLoadFailed) {
    return <ListLoadFailed onRetry={() => void projectsQuery.refetch()} />;
  }

  if (isLoading)
    return (
      <div className="p-6 text-sm" style={{ color: 'var(--flow-text-dim)' }}>
        {t('flow.cycles.loading')}
      </div>
    );

  // Without this a 500 fell through to the empty state, which reads as "no
  // cycles yet" and invites the user to create one that already exists.
  if (loadFailed) {
    return <ListLoadFailed onRetry={() => void cyclesQuery.refetch()} />;
  }

  const activeCycles = cycles.filter((c) => c.status === 'active');
  const velocity = buildVelocity(cycles);
  const showVelocity = velocity.entries.some((e) => e.committed > 0 || e.completed > 0);
  // Soonest first, so the next cycle reads first.
  const upcoming = cycles
    .filter((c) => c.status === 'upcoming')
    .sort((a, b) => a.startDate.localeCompare(b.startDate));
  const completed = cycles.filter((c) => c.status === 'completed');

  return (
    <div className="flex flex-col h-full overflow-auto">
      <HelmetContainer title={`${t('flow.shell.cycles')} · Flow`} />
      <div
        className="flex flex-col gap-3 px-6 py-4 shrink-0 lg:flex-row lg:items-center lg:justify-between"
        style={{ borderBottom: '1px solid var(--flow-border)' }}
      >
        <div>
          <GuideBeside guide="flow.cycles" className="gap-4 pe-3.5">
            <h1 className="text-flow-title font-semibold" style={{ color: 'var(--flow-text)' }}>
              {t('flow.shell.cycles')}
            </h1>
          </GuideBeside>
          <p className="text-flow-meta" style={{ color: 'var(--flow-text-dim)' }}>
            {t('flow.cycles.subtitle')}
          </p>
        </div>
        <div className="flex min-w-0 items-center gap-2">
          <label className="flex min-w-0 flex-1 items-center gap-1.5 lg:flex-auto">
            {/* Visible, not sr-only. S-15 asks for a Project label, and a
                selector holding a 60-character truncated project name is
                exactly the case where the reader needs to know what the
                truncated thing is. */}
            <span
              className="hidden shrink-0 text-flow-meta sm:inline"
              style={{ color: 'var(--flow-text-muted)' }}
            >
              {t('flow.cycles.project')}
            </span>
            <select
              value={selectedProjectId}
              title={projects.find((p) => p.id === selectedProjectId)?.name}
              onChange={(e) => setProjectId(e.target.value)}
              aria-label={t('flow.cycles.project')}
              className="min-h-[44px] w-full min-w-0 rounded-md px-2 text-flow-title sm:min-h-0 lg:w-auto sm:py-1.5 sm:text-flow-meta"
              style={fieldStyle}
            >
              {projects.length === 0 ? (
                <option value="">{t('flow.cycles.noProjects')}</option>
              ) : (
                projects.map((p) => (
                  <option key={p.id} value={p.id}>
                    {p.name}
                  </option>
                ))
              )}
            </select>
          </label>
          <button
            type="button"
            onClick={() => setShowCreate(true)}
            disabled={!selectedProjectId}
            aria-describedby={selectedProjectId ? undefined : NO_PROJECT_GATE_ID}
            className="flex shrink-0 items-center gap-1.5 px-3 py-1.5 rounded-sm text-flow-meta font-semibold disabled:opacity-40"
            style={{ background: 'var(--flow-action-bg)', color: 'var(--flow-on-accent)' }}
          >
            <Plus size={11} /> {t('flow.cycles.newCycle')}
          </button>
        </div>
      </div>

      {/* A cycle belongs to a project, so with no project there is nothing to
          create one against. The button was simply dim, which is the case
          root CLAUDE.md rule 12 exists for: state the reason or drop the
          control. */}
      {!selectedProjectId && (
        <GateNotice
          id={NO_PROJECT_GATE_ID}
          className="mx-6 mt-3"
          reason={t('flow.cycles.newCycleGate')}
        />
      )}

      {showCreate && (
        <div
          className="mx-6 mt-4 rounded-xl p-5 space-y-3"
          style={{ background: 'var(--flow-card)', border: '1px solid var(--flow-border)' }}
        >
          <input
            value={newName}
            onChange={(e) => setNewName(e.target.value)}
            placeholder={t('flow.cycles.namePlaceholder')}
            className="w-full rounded-md px-3 py-2 text-flow-meta"
            style={fieldStyle}
            autoFocus
          />
          <GuideBeside guide="flow.cycles.dates" className="gap-4 pe-3.5">
            <div className="flex gap-2">
              <DatePicker
                value={newStart}
                onChange={(value) => {
                  setNewStart(value);
                  if (newWeeks !== null) setNewEnd(endDateForLength(value, newWeeks));
                }}
                locale={i18n.language}
                aria-label={t('flow.cycles.startDate')}
                labels={{
                  placeholder: t('flow.cycles.startDate'),
                  previousMonth: t('flowCommon.datePicker.previousMonth'),
                  nextMonth: t('flowCommon.datePicker.nextMonth'),
                }}
                className="text-flow-meta"
              />
              <DatePicker
                value={newEnd}
                onChange={(value) => {
                  setNewEnd(value);
                  setNewWeeks(presetWeeks(newStart, value));
                }}
                minDate={newStart || undefined}
                locale={i18n.language}
                aria-label={t('flow.cycles.endDate')}
                labels={{
                  placeholder: t('flow.cycles.endDate'),
                  previousMonth: t('flowCommon.datePicker.previousMonth'),
                  nextMonth: t('flowCommon.datePicker.nextMonth'),
                }}
                className="text-flow-meta"
              />
            </div>
          </GuideBeside>
          <CycleLengthPresets
            weeks={newWeeks}
            showCustom={Boolean(newStart && newEnd)}
            onPick={(weeks) => {
              setNewWeeks(weeks);
              if (newStart) setNewEnd(endDateForLength(newStart, weeks));
            }}
          />
          <div className="flex gap-2">
            <button
              type="button"
              onClick={() => {
                if (!newName.trim() || !newStart || !newEnd || !selectedProjectId) {
                  toast.error(t('flowErrors.generic'));
                  return;
                }
                createCycle.mutate(
                  {
                    projectId: selectedProjectId,
                    name: newName,
                    startDate: newStart,
                    endDate: newEnd,
                  },
                  {
                    onSuccess: () => {
                      toast.success(t('flowToasts.cycle.created'));
                      setShowCreate(false);
                      setNewName('');
                      setNewStart('');
                      setNewEnd('');
                      setNewWeeks(2);
                    },
                  }
                );
              }}
              disabled={createCycle.isPending || !newName.trim() || !newStart || !newEnd}
              className="px-3 py-1.5 rounded-sm text-flow-meta font-semibold disabled:opacity-50"
              style={{ background: 'var(--flow-action-bg)', color: 'var(--flow-on-accent)' }}
            >
              {createCycle.isPending ? t('flow.cycles.creating') : t('flow.cycles.create')}
            </button>
            <button
              type="button"
              onClick={() => {
                setShowCreate(false);
                setNewName('');
                setNewStart('');
                setNewEnd('');
                setNewWeeks(2);
              }}
              className="px-3 py-1.5 rounded-sm text-flow-meta"
              style={{ color: 'var(--flow-text-muted)' }}
            >
              {t('flow.cycles.cancel')}
            </button>
          </div>
        </div>
      )}
      {cycles.length === 0 && !showCreate ? (
        <div className="flex-1 flex flex-col items-center justify-center p-6">
          <EmptyState
            icon={Timer}
            title={t('flow.cycles.emptyTitle')}
            description={t('flow.cycles.emptyDescription')}
            action={
              selectedProjectId
                ? {
                    label: t('flow.cycles.createFirst'),
                    onClick: () => setShowCreate(true),
                  }
                : undefined
            }
          />
        </div>
      ) : (
        <div className="p-6 max-w-4xl space-y-8">
          {activeCycles.map((active) => (
            <motion.section
              key={active.id}
              initial={{ opacity: 0, y: 6 }}
              animate={{ opacity: 1, y: 0 }}
              className="rounded-xl p-6"
              style={{
                // Both stops follow the accent. The far stop was
                // `rgba(100,197,185,0.02)`, the shipped teal written out, so a
                // workspace on any other accent got a gradient that started in
                // their colour and ended in Flow's (rtylr#1242).
                background: `linear-gradient(135deg, var(--accent-muted) 0%, ${withAlpha('var(--accent)', 2)} 100%)`,
                border: '1px solid var(--accent-border)',
              }}
            >
              <div className="flex items-center gap-2 mb-3">
                <span
                  className="h-2 w-2 rounded-full"
                  style={{ background: 'var(--flow-status-approved)' }}
                />
                <span
                  className="text-flow-meta uppercase tracking-wider font-semibold"
                  style={{ color: 'var(--flow-status-approved)' }}
                >
                  {t('flow.cycles.activeCycle')}
                </span>
              </div>
              <h2 className="text-flow-screen font-bold mb-2" style={{ color: 'var(--flow-text)' }}>
                <Link
                  to="/flow/cycles/$cycleId"
                  params={{ cycleId: active.id }}
                  className="hover:underline"
                >
                  {active.name}
                </Link>
              </h2>
              <div
                className="flex items-center gap-2 text-flow-meta"
                style={{ color: 'var(--flow-text-muted)' }}
              >
                <span>{formatShortDate(active.startDate, i18n.language)}</span>
                <ArrowRight size={10} />
                <span>{formatShortDate(active.endDate, i18n.language)}</span>
              </div>
              <div className="mt-4">
                <CycleProgress cycle={active} projectId={selectedProjectId} />
              </div>
            </motion.section>
          ))}

          {showVelocity && (
            <section>
              <GuideBeside guide="flow.cycles.velocity" className="gap-4 pe-3.5">
                <h3
                  className="text-flow-meta font-semibold uppercase tracking-wider mb-3"
                  style={{ color: 'var(--flow-text-muted)' }}
                >
                  {t('flow.cycles.velocity.title')}
                </h3>
              </GuideBeside>
              <VelocityChart entries={velocity.entries} average={velocity.average} />
            </section>
          )}

          {upcoming.length > 0 && (
            <CycleSection title={t('flow.cycles.sectionUpcoming')} cycles={upcoming} />
          )}
          {completed.length > 0 && (
            <CycleSection title={t('flow.cycles.sectionCompleted')} cycles={completed} />
          )}
        </div>
      )}
    </div>
  );
};

const CycleSection: React.FC<{ title: string; cycles: ApiCycle[] }> = ({ title, cycles }) => {
  const { t } = useTranslation();
  return (
    <section>
      <h3
        className="text-flow-meta font-semibold uppercase tracking-wider mb-3"
        style={{ color: 'var(--flow-text-muted)' }}
      >
        {title}
      </h3>
      <div className="space-y-2">
        {cycles.map((c) => (
          <Link
            key={c.id}
            to="/flow/cycles/$cycleId"
            params={{ cycleId: c.id }}
            className="flow-focus rounded-lg px-4 py-3 flex items-center gap-4 transition-colors hover:bg-[var(--flow-hover)]"
            style={{
              background: 'var(--flow-card)',
              border: '1px solid var(--flow-border)',
            }}
          >
            <div className="flex-1 min-w-0">
              <div className="flex items-center gap-2 mb-1">
                <Timer size={12} style={{ color: 'var(--flow-text-muted)' }} />
                <span
                  className="text-flow-body font-semibold truncate"
                  style={{ color: 'var(--flow-text)' }}
                >
                  {c.name}
                </span>
              </div>
              <p className="text-flow-meta" style={{ color: 'var(--flow-text-dim)' }}>
                {t('flow.cycles.dateRange', {
                  start: formatShortDate(c.startDate, t('flowCommon.dateLocale')),
                  end: formatShortDate(c.endDate, t('flowCommon.dateLocale')),
                })}
                {c.scope > 0 && (
                  <>
                    {' · '}
                    {t('flow.cycles.taskCount', { done: c.completed, total: c.scope })}
                  </>
                )}
              </p>
            </div>
            <CycleBadge cycle={c} compact showState />
          </Link>
        ))}
      </div>
    </section>
  );
};

export default Cycles;
