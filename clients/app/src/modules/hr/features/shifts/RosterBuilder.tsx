import { GuideBeside } from '../../../../shared/components/GuideBeside';
import { useTopicAvailable } from '@voxire/guide';
import React, { useState, useMemo, useRef } from 'react';
import { pageTitle } from '../../shared/lib/pageTitle';
import { useTranslation } from 'react-i18next';
import { HelmetContainer } from '@voxire/components';
import { toast } from 'sonner';
import { Send, ChevronLeft, ChevronRight, AlertTriangle } from 'lucide-react';
import { useVirtualizer } from '@tanstack/react-virtual';
import {
  useGetRoster,
  useListShifts,
  useCreateShiftAssignment,
  usePublishRoster,
  useSetShiftOutcome,
} from '../../shared/hooks/queries/useShifts';
import type { RosterEntry, ShiftAssignment } from '../../shared/hooks/queries/useShifts';
import {
  SectionHeader,
  Button,
  Skeleton,
  Card,
  Modal,
  Select,
  Label,
} from '../../shared/components/ui';
import { ErrorBoundary, EmptyState } from '@voxire/ui';
import { toLocalIso } from '../../shared/lib/dateUtils';
import { addDays } from '../../shared/lib/hrDateUtils';

const DAY_KEYS = ['mon', 'tue', 'wed', 'thu', 'fri', 'sat', 'sun'] as const;

const SHIFT_COLORS = [
  'var(--hr-shift-purple)',
  'var(--hr-shift-green)',
  'var(--hr-shift-amber)',
  'var(--hr-shift-red)',
  'var(--hr-shift-blue)',
  'var(--hr-shift-pink)',
  'var(--hr-shift-teal)',
];

function getWeekStart(offset: number): string {
  const now = new Date();
  const dayOfWeek = now.getDay() === 0 ? 6 : now.getDay() - 1;
  const start = new Date(now);
  start.setDate(now.getDate() - dayOfWeek + offset * 7);
  return toLocalIso(start);
}

function formatWeekLabel(weekStart: string): string {
  const start = new Date(weekStart);
  const end = new Date(start);
  end.setDate(start.getDate() + 6);
  return `${start.toLocaleDateString(undefined, { month: 'short', day: 'numeric' })} – ${end.toLocaleDateString(undefined, { month: 'short', day: 'numeric', year: 'numeric' })}`;
}

const OUTCOMES = {
  scheduled: { label: 'hrShifts.statuses.scheduled', color: '' },
  completed: { label: 'hrShifts.statuses.completed', color: 'var(--hr-shift-green)' },
  no_show: { label: 'hrShifts.statuses.noShow', color: 'var(--hr-shift-red)' },
  cancelled: { label: 'hrShifts.statuses.cancelled', color: 'var(--hr-text-muted)' },
};
type Outcome = keyof typeof OUTCOMES;
const outcomeOf = (status: string): Outcome =>
  status in OUTCOMES ? (status as Outcome) : 'scheduled';

/** The server sends `09:00:00`. */
const hoursAndMinutes = (time = ''): string => time.slice(0, 5);

const ROW_HEIGHT = 56;

/** Names, then seven days. Narrower screens scroll sideways past the names. */
const WEEK_GRID =
  'grid grid-cols-[clamp(112px,28vw,160px)_repeat(7,minmax(96px,1fr))] md:grid-cols-[160px_repeat(7,minmax(88px,1fr))]';
const NAME_CELL: React.CSSProperties = {
  position: 'sticky',
  insetInlineStart: 0,
  zIndex: 1,
  background: 'var(--hr-card)',
  // The line before the days. A border would scroll away with the first day.
  boxShadow: '1px 0 var(--hr-border), -1px 0 var(--hr-border)',
};

/** Browsers leave a cell half hidden behind the pinned names. A tap must not move the grid. */
const revealKeyboardFocus = ({ target, currentTarget }: React.FocusEvent): void => {
  if (target !== currentTarget && target.matches(':focus-visible'))
    target.scrollIntoView({ block: 'nearest', inline: 'nearest' });
};

interface AssignModalState {
  open: boolean;
  staffId: number;
  date: string;
}

const RosterBuilderInner = (): React.JSX.Element => {
  const hasGuide = useTopicAvailable('hr.roster.assign');
  const { t } = useTranslation('hrCommon');
  const [weekOffset, setWeekOffset] = useState(0);
  const weekStart = useMemo(() => getWeekStart(weekOffset), [weekOffset]);
  const { data: roster, isLoading, refetch } = useGetRoster({ weekStart });
  const { data: shifts } = useListShifts();
  const assignMutation = useCreateShiftAssignment();
  const publishMutation = usePublishRoster();

  const [assignModal, setAssignModal] = useState<AssignModalState>({
    open: false,
    staffId: 0,
    date: '',
  });
  const [selectedShiftId, setSelectedShiftId] = useState<number>(0);
  const [judged, setJudged] = useState<ShiftAssignment | null>(null);

  const parentRef = useRef<HTMLDivElement>(null);

  const entries: RosterEntry[] = roster ?? [];

  const rowVirtualizer = useVirtualizer({
    count: entries.length,
    getScrollElement: () => parentRef.current,
    estimateSize: () => ROW_HEIGHT,
    overscan: 5,
  });

  const weekDates = useMemo((): string[] => {
    // addDays does the arithmetic in UTC on the ISO string. Building a Date
    // from weekStart and stepping it with a local setter lost the day the
    // clocks go forward, which put a whole roster week on the wrong dates.
    return Array.from({ length: 7 }, (_, i) => addDays(weekStart, i));
  }, [weekStart]);

  const openAssignModal = (staffId: number, date: string): void => {
    setAssignModal({ open: true, staffId, date });
    setSelectedShiftId(0);
  };

  const handleAssign = (): void => {
    if (selectedShiftId === 0) return;
    assignMutation.mutate(
      { staffId: assignModal.staffId, shiftId: selectedShiftId, date: assignModal.date },
      {
        onSuccess: () => setAssignModal({ open: false, staffId: 0, date: '' }),
        onError: () => toast.error(t('hrErrors.assignShift')),
      }
    );
  };

  const handlePublish = (): void => {
    if (hasConflicts) {
      toast.error(t('hrShifts.roster.cannotPublishConflicts'));
      return;
    }
    publishMutation.mutate(weekStart, {
      onSuccess: () => toast.success(t('hrShifts.roster.published')),
      onError: () => toast.error(t('hrErrors.publishRoster')),
    });
  };

  const hasConflicts = entries.some((e) => e.assignments.some((a) => a.conflict));

  if (isLoading) {
    return (
      <div style={{ display: 'flex', flexDirection: 'column', gap: 16 }}>
        <Skeleton height={32} width={200} />
        <Skeleton height={400} />
      </div>
    );
  }

  return (
    <div style={{ display: 'flex', flexDirection: 'column', gap: 20 }}>
      <SectionHeader
        guide="hr.roster"
        title={t('hrShifts.roster.title')}
        subtitle={formatWeekLabel(weekStart)}
        right={
          <div style={{ display: 'flex', alignItems: 'center', gap: 8, flexWrap: 'wrap' }}>
            <Button
              variant="ghost"
              onClick={() => setWeekOffset((o) => o - 1)}
              aria-label={t('hrShifts.prevWeek')}
            >
              <ChevronLeft size={14} />
            </Button>
            <Button
              variant="ghost"
              onClick={() => setWeekOffset((o) => o + 1)}
              aria-label={t('hrShifts.nextWeek')}
            >
              <ChevronRight size={14} />
            </Button>
            <GuideBeside guide="hr.roster.publish" className="gap-4 pe-5 min-h-11">
              <Button
                variant="primary"
                icon={<Send size={13} />}
                onClick={handlePublish}
                disabled={publishMutation.isPending}
              >
                {publishMutation.isPending ? t('hrCommon.loading') : t('hrShifts.roster.publish')}
              </Button>
            </GuideBeside>
          </div>
        }
      />

      {hasConflicts && (
        <div
          style={{
            display: 'flex',
            alignItems: 'center',
            gap: 8,
            padding: '10px 14px',
            borderRadius: 8,
            background: 'color-mix(in srgb, var(--hr-shift-red) 8%, transparent)',
            border: '1px solid color-mix(in srgb, var(--hr-shift-red) 20%, transparent)',
            color: 'var(--hr-shift-red)',
            fontSize: 12,
            fontWeight: 600,
          }}
        >
          <AlertTriangle size={14} />
          {t('hrShifts.roster.conflictsWarning')}
        </div>
      )}

      {entries.length === 0 ? (
        <EmptyState
          icon={AlertTriangle}
          title={t('hrShifts.roster.emptyTitle')}
          description={t('hrShifts.roster.emptyDescription')}
          action={{ label: t('hrCommon.refresh'), onClick: () => refetch() }}
        />
      ) : (
        // The card shows the box's focus: inside it the pinned days and names cover the outline.
        <Card
          className="has-[>[role=region]:focus-visible]:outline-2 has-[>[role=region]:focus-visible]:outline-[var(--app-focus,var(--dash-text-dim))]"
          style={{ padding: 0, overflow: 'hidden' }}
        >
          {/* One box scrolls both ways, so the days and the names stay with their rows. */}
          <div
            ref={parentRef}
            role="region"
            tabIndex={0}
            onFocus={revealKeyboardFocus}
            aria-label={t('hrShifts.roster.title')}
            className="max-h-[75dvh] scroll-ps-[clamp(112px,28vw,160px)] scroll-pt-14 outline-none md:max-h-[1176px] md:scroll-ps-[160px]"
            style={{ overflow: 'auto' }}
          >
            <div style={{ minWidth: 'min-content' }}>
              <div
                className={WEEK_GRID}
                style={{
                  position: 'sticky',
                  top: 0,
                  zIndex: 2,
                  background: 'var(--hr-card)',
                  borderBottom: '1px solid var(--hr-border)',
                }}
              >
                <div
                  className="px-2 md:px-3.5"
                  style={{
                    ...NAME_CELL,
                    paddingBlock: 10,
                    fontSize: 11,
                    fontWeight: 600,
                    color: 'var(--hr-text-muted)',
                    textTransform: 'uppercase',
                  }}
                >
                  {t('hrShifts.roster.employee')}
                </div>
                {DAY_KEYS.map((key, i) => (
                  <div
                    key={key}
                    style={{
                      padding: '10px 8px',
                      fontSize: 11,
                      fontWeight: 600,
                      color: 'var(--hr-text-muted)',
                      textTransform: 'uppercase',
                      textAlign: 'center',
                      borderInlineStart: i > 0 ? '1px solid var(--hr-border)' : undefined,
                    }}
                  >
                    {t(`hrTimesheets.days.${key}`)}
                    <div
                      style={{
                        fontSize: 10,
                        fontWeight: 500,
                        color: 'var(--hr-text-dim)',
                        marginTop: 2,
                      }}
                    >
                      {new Date(weekDates[i]).getDate()}
                    </div>
                  </div>
                ))}
              </div>
              <div style={{ height: rowVirtualizer.getTotalSize(), position: 'relative' }}>
                {rowVirtualizer.getVirtualItems().map((virtualRow) => {
                  const entry = entries[virtualRow.index];
                  return (
                    <div
                      key={entry.staffId}
                      className={WEEK_GRID}
                      style={{
                        position: 'absolute',
                        top: 0,
                        insetInlineStart: 0,
                        width: '100%',
                        height: virtualRow.size,
                        transform: `translateY(${virtualRow.start}px)`,
                        gridTemplateRows: 'minmax(0, 1fr)',
                        borderBottom: '1px solid var(--hr-border)',
                      }}
                    >
                      <div
                        className="px-2 md:px-3.5"
                        style={{
                          ...NAME_CELL,
                          display: 'flex',
                          alignItems: 'center',
                          fontSize: 12,
                          fontWeight: 600,
                          color: 'var(--hr-text)',
                        }}
                      >
                        {/* The padding keeps the tails of letters that the line limit would cut. */}
                        <span
                          dir="auto"
                          title={entry.staffName}
                          className="-mx-[3px] -mb-[3px] line-clamp-4 px-[3px] pb-[3px] text-left leading-[1.1] md:leading-[1.3] [[dir='rtl']_&]:text-right"
                        >
                          {entry.staffName}
                        </span>
                      </div>
                      {weekDates.map((date, i) => {
                        const cellAssignments = entry.assignments.filter((a) => a.date === date);
                        return (
                          <div
                            key={date}
                            onClick={() => openAssignModal(entry.staffId, date)}
                            style={{
                              padding: 4,
                              borderInlineStart: i > 0 ? '1px solid var(--hr-border)' : undefined,
                              cursor: 'pointer',
                              display: 'flex',
                              flexDirection: 'column',
                              gap: 2,
                              minHeight: 48,
                            }}
                            role="button"
                            tabIndex={0}
                            aria-label={t('hrShifts.roster.assignShift')}
                            onKeyDown={(e) => {
                              if (e.key === 'Enter' || e.key === ' ')
                                openAssignModal(entry.staffId, date);
                            }}
                          >
                            {cellAssignments.map((a) => (
                              <ShiftChip key={a.id} assignment={a} onOpen={() => setJudged(a)} />
                            ))}
                          </div>
                        );
                      })}
                    </div>
                  );
                })}
              </div>
            </div>
          </div>
        </Card>
      )}

      {/* Assign shift modal */}
      <Modal
        hasGuide={hasGuide}
        open={assignModal.open}
        onClose={() => setAssignModal({ open: false, staffId: 0, date: '' })}
        title={t('hrShifts.roster.assignShift')}
        width={360}
      >
        <div style={{ display: 'flex', flexDirection: 'column', gap: 14 }}>
          <div>
            <Label guide="hr.roster.assign">{t('hrShifts.roster.selectShift')}</Label>
            <Select
              value={selectedShiftId}
              onChange={(e) => setSelectedShiftId(Number(e.target.value))}
            >
              <option value={0}>{t('hrShifts.roster.choosePlaceholder')}</option>
              {(shifts ?? []).map((s) => (
                <option key={s.id} value={s.id}>
                  {hoursAndMinutes(s.startTime)} – {hoursAndMinutes(s.endTime)} ({s.name})
                </option>
              ))}
            </Select>
          </div>
          <div style={{ display: 'flex', justifyContent: 'flex-end', gap: 8 }}>
            <Button
              variant="ghost"
              onClick={() => setAssignModal({ open: false, staffId: 0, date: '' })}
            >
              {t('hrCommon.cancel')}
            </Button>
            <Button
              variant="primary"
              onClick={handleAssign}
              disabled={selectedShiftId === 0 || assignMutation.isPending}
            >
              {assignMutation.isPending ? t('hrCommon.loading') : t('hrShifts.roster.assign')}
            </Button>
          </div>
        </div>
      </Modal>
      {judged && <OutcomeModal assignment={judged} onClose={() => setJudged(null)} />}
    </div>
  );
};

const OutcomeModal = ({
  assignment,
  onClose,
}: {
  assignment: ShiftAssignment;
  onClose: () => void;
}): React.JSX.Element => {
  const { t } = useTranslation('hrCommon');
  const hasGuide = useTopicAvailable('hr.roster.outcome');
  const current = outcomeOf(assignment.status);
  const [status, setStatus] = useState<string>(current);
  const save = useSetShiftOutcome();
  return (
    <Modal
      hasGuide={hasGuide}
      open
      onClose={onClose}
      title={t('hrShifts.outcome.title')}
      width={360}
    >
      <div style={{ display: 'flex', flexDirection: 'column', gap: 14 }}>
        <div>
          <Label guide="hr.roster.outcome" htmlFor="shift-outcome">
            {assignment.date} · {hoursAndMinutes(assignment.startTime)}–
            {hoursAndMinutes(assignment.endTime)}
          </Label>
          <Select id="shift-outcome" value={status} onChange={(e) => setStatus(e.target.value)}>
            {Object.entries(OUTCOMES).map(([value, { label }]) => (
              <option key={value} value={value}>
                {t(label)}
              </option>
            ))}
          </Select>
          <p style={{ margin: '6px 0 0', fontSize: 12, color: 'var(--hr-text-muted)' }}>
            {t('hrShifts.outcome.hint')}
          </p>
        </div>
        <div style={{ display: 'flex', justifyContent: 'flex-end', gap: 8 }}>
          <Button variant="ghost" onClick={onClose}>
            {t('hrCommon.cancel')}
          </Button>
          <Button
            variant="primary"
            onClick={() => save.mutate({ id: assignment.id, status }, { onSuccess: onClose })}
            disabled={status === current || save.isPending}
          >
            {save.isPending ? t('hrCommon.loading') : t('hrCommon.save')}
          </Button>
        </div>
      </div>
    </Modal>
  );
};

const ShiftChip = ({
  assignment,
  onOpen,
}: {
  assignment: ShiftAssignment;
  onOpen: () => void;
}): React.JSX.Element => {
  const { t } = useTranslation('hrCommon');
  const outcome = OUTCOMES[outcomeOf(assignment.status)];
  const color =
    outcome.color || assignment.color || SHIFT_COLORS[assignment.shiftId % SHIFT_COLORS.length];
  return (
    <button
      type="button"
      className="px-0.5 text-[12px] leading-[1.25] md:px-1.5 md:text-[9px] md:[line-height:inherit]"
      title={t('hrShifts.outcome.title')}
      onClick={(event) => {
        event.stopPropagation();
        onOpen();
      }}
      onKeyDown={(event) => event.stopPropagation()}
      style={{
        cursor: 'pointer',
        textAlign: 'start',
        paddingBlock: 2,
        borderRadius: 4,
        fontWeight: 600,
        background: assignment.conflict
          ? 'color-mix(in srgb, var(--hr-shift-red) 15%, transparent)'
          : `color-mix(in srgb, ${color} 13%, transparent)`,
        color: assignment.conflict ? 'var(--hr-shift-red)' : color,
        border: assignment.conflict
          ? '1px solid color-mix(in srgb, var(--hr-shift-red) 30%, transparent)'
          : `1px solid color-mix(in srgb, ${color} 20%, transparent)`,
        overflow: 'hidden',
        textOverflow: 'ellipsis',
        whiteSpace: 'nowrap',
      }}
    >
      {hoursAndMinutes(assignment.startTime)}–{hoursAndMinutes(assignment.endTime)}
      {outcome.color && <div>{t(outcome.label)}</div>}
    </button>
  );
};

const RosterBuilder = (): React.JSX.Element => {
  const { t } = useTranslation('hrCommon');
  return (
    <>
      <HelmetContainer title={pageTitle(t('hrNav.rosterBuilder'))} />
      <ErrorBoundary>
        <RosterBuilderInner />
      </ErrorBoundary>
    </>
  );
};

export default RosterBuilder;
