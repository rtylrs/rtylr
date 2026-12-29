import { GuideBeside } from '../../../../shared/components/GuideBeside';
import { useTopicAvailable } from '@voxire/guide';
import React, { useState, useMemo, useRef } from 'react';
import { useTranslation } from 'react-i18next';
import { toast } from 'sonner';
import { HelmetContainer } from '@voxire/components';
import { ChevronLeft, ChevronRight, Send } from 'lucide-react';
import { useDefaultWorkSchedule } from '../../shared/hooks/queries/useSetup';
import {
  useHrSettings,
  usePublishWeek,
  useUpsertShift,
  useDeleteShift,
} from '../../shared/hooks/useHrExtras';
import { useShifts } from './useShifts';
import { toLocalDateString as dayStr } from '../../shared/utils/dateRange';
import {
  Card,
  SectionHeader,
  QueryError,
  Skeleton,
  Button,
  Modal,
  Input,
  Label,
  Select,
  useIsMobile,
} from '../../shared/components/ui';
import ShiftCell from '../../shared/components/ShiftCell';
import { ScheduleShift } from '../../shared/services/hrExtras';

function addDays(d: Date, n: number) {
  const r = new Date(d);
  r.setDate(r.getDate() + n);
  return r;
}

const ROLE_COLORS = ['#8b5cf6', '#10b981', '#3b82f6', '#f59e0b', '#ef4444'];

const Schedule: React.FC = () => {
  const hasGuide = useTopicAvailable('hr.schedule.shift');
  const { t, i18n } = useTranslation('hrCommon');
  const settings = useHrSettings();
  const defaults = useDefaultWorkSchedule(settings.data?.defaultWorkScheduleId);
  const firstDay = settings.data?.workWeekStart === 'Sunday' ? 0 : 1;
  const isMobile = useIsMobile(900);
  const [anchor, setAnchor] = useState(() => new Date());
  const weekStart = useMemo(
    () => addDays(anchor, -((anchor.getDay() - firstDay + 7) % 7)),
    [anchor, firstDay]
  );
  const days = useMemo(
    () => Array.from({ length: 7 }, (_, i) => addDays(weekStart, i)),
    [weekStart]
  );

  const { schedule, shifts, staffQuery, staff } = useShifts(days.map(dayStr));
  const saveInFlight = useRef(false);
  const publish = usePublishWeek();
  const upsert = useUpsertShift();
  const del = useDeleteShift();

  const [modalOpen, setModalOpen] = useState(false);
  const [editing, setEditing] = useState<Partial<ScheduleShift> | null>(null);

  const grid = useMemo(() => {
    const map = new Map<string, ScheduleShift[]>();
    days.forEach((d) => map.set(dayStr(d), []));
    shifts.forEach((shift) => map.get(shift.day)?.push(shift));
    return map;
  }, [days, shifts]);

  const openNew = (day: string) => {
    setEditing({
      day,
      start: defaults.data?.startTime || '09:00',
      end: defaults.data?.endTime || '17:00',
      color: ROLE_COLORS[0],
      published: false,
    });
    setModalOpen(true);
  };

  const saveShift = () => {
    if (saveInFlight.current) return;
    if (!editing || !editing.staffId || !editing.day || !editing.start || !editing.end) {
      toast.error(t('hrShifts.schedule.fillAllFields'));
      return;
    }
    const who = staff?.find((s) => s.id === editing.staffId);
    if (!who) return;
    saveInFlight.current = true;
    upsert.mutate(
      {
        id: editing.id,
        staffId: who.id,
        staffName: who.name,
        role: who.role,
        day: editing.day!,
        start: editing.start!,
        end: editing.end!,
        color: editing.color ?? ROLE_COLORS[0],
        published: editing.published ?? false,
      },
      {
        onSuccess: () => {
          toast.success(t('hrShifts.schedule.shiftSaved'));
          setModalOpen(false);
          setEditing(null);
        },
        onSettled: () => {
          saveInFlight.current = false;
        },
      }
    );
  };

  const weekLabel = `${weekStart.toLocaleDateString(i18n.language, {
    month: 'short',
    day: 'numeric',
  })} - ${addDays(weekStart, 6).toLocaleDateString(i18n.language, { month: 'short', day: 'numeric' })}`;

  if (settings.isError)
    return <QueryError onRetry={() => void settings.refetch()} isRetrying={settings.isFetching} />;
  if (schedule.isError) {
    return <QueryError onRetry={() => void schedule.refetch()} isRetrying={schedule.isFetching} />;
  }

  if (schedule.isPending || settings.isPending) return <Skeleton height={260} />;

  return (
    <>
      <HelmetContainer title={t('hrShifts.schedule.metaTitle')} />
      <div style={{ display: 'flex', flexDirection: 'column', gap: 20 }}>
        <SectionHeader
          guide="hr.schedule"
          title={t('hrShifts.schedule.title')}
          subtitle={t('hrShifts.schedule.subtitle')}
          right={
            <div style={{ display: 'flex', gap: 6, flexWrap: 'wrap' }}>
              <Button
                aria-label={t('hrShifts.prevWeek')}
                icon={<ChevronLeft size={13} />}
                onClick={() => setAnchor(addDays(anchor, -7))}
              />
              <Button onClick={() => setAnchor(new Date())}>{t('hrShifts.today')}</Button>
              <Button
                aria-label={t('hrShifts.nextWeek')}
                icon={<ChevronRight size={13} />}
                onClick={() => setAnchor(addDays(anchor, 7))}
              />
              <GuideBeside guide="hr.schedule.publish" className="gap-4 pe-5 min-h-11">
                <Button
                  variant="primary"
                  icon={<Send size={13} />}
                  onClick={() =>
                    publish.mutate(dayStr(weekStart), {
                      onSuccess: () => toast.success(t('hrShifts.schedule.weekPublished')),
                    })
                  }
                >
                  {t('hrShifts.schedule.publishWeek')}
                </Button>
              </GuideBeside>
            </div>
          }
        />
        <GuideBeside guide="hr.schedule.delete" className="gap-4 pe-5 min-h-11">
          <p style={{ margin: 0, fontSize: 12, color: 'var(--hr-text-muted)' }}>{weekLabel}</p>
        </GuideBeside>

        {defaults.isError && (
          <QueryError onRetry={() => void defaults.refetch()} isRetrying={defaults.isFetching} />
        )}
        {staffQuery.isError && (
          <Card role="alert" style={{ display: 'flex', alignItems: 'center', gap: 12 }}>
            <span>{t('hrStaff.restricted.title')}</span>
            <Button onClick={() => void staffQuery.refetch()} disabled={staffQuery.isFetching}>
              {t('hrCommon.retry')}
            </Button>
          </Card>
        )}

        <Card style={{ padding: 0, overflow: 'hidden' }}>
          <div style={{ overflowX: 'auto' }}>
            <div
              style={{
                display: 'grid',
                gridTemplateColumns: 'repeat(7, minmax(120px, 1fr))',
                minWidth: 840,
              }}
            >
              {days.map((d) => (
                <div key={d.toISOString()} style={{ borderRight: '1px solid var(--hr-border)' }}>
                  <div
                    style={{
                      padding: '10px 12px',
                      background: 'var(--hr-hover)',
                      borderBottom: '1px solid var(--hr-border)',
                    }}
                  >
                    <div
                      style={{
                        fontSize: 10,
                        color: 'var(--hr-text-muted)',
                        textTransform: 'uppercase',
                        fontWeight: 600,
                      }}
                    >
                      {d.toLocaleDateString(i18n.language, { weekday: 'short' })}
                    </div>
                    <div style={{ fontSize: 14, fontWeight: 700, color: 'var(--hr-text)' }}>
                      {d.toLocaleDateString(i18n.language, { day: 'numeric' })}
                    </div>
                  </div>
                  <div
                    style={{
                      padding: 8,
                      minHeight: 260,
                      display: 'flex',
                      flexDirection: 'column',
                      gap: 6,
                    }}
                  >
                    {(grid.get(dayStr(d)) ?? []).map((sh) => (
                      <ShiftCell
                        key={sh.id}
                        shift={sh}
                        onClick={() => {
                          toast.warning(
                            t('hrShifts.schedule.confirmDelete', { name: sh.staffName }),
                            {
                              action: {
                                label: t('hrCommon.delete'),
                                onClick: () =>
                                  del.mutate(sh.id, {
                                    onSuccess: () =>
                                      toast.success(t('hrShifts.schedule.shiftRemoved')),
                                  }),
                              },
                            }
                          );
                        }}
                      />
                    ))}
                    <button
                      type="button"
                      disabled={!staff || defaults.isLoading || defaults.isError}
                      onClick={() => openNew(dayStr(d))}
                      style={{
                        padding: '6px',
                        borderRadius: 8,
                        border: '1px dashed var(--hr-border)',
                        background: 'transparent',
                        color: 'var(--hr-text-muted)',
                        fontSize: 10,
                        cursor: 'pointer',
                      }}
                    >
                      {t('hrShifts.schedule.addShift')}
                    </button>
                  </div>
                </div>
              ))}
            </div>
          </div>
        </Card>

        <Modal
          hasGuide={hasGuide}
          open={modalOpen}
          onClose={() => setModalOpen(false)}
          title={t('hrShifts.schedule.newShift')}
        >
          {editing && (
            <div style={{ display: 'flex', flexDirection: 'column', gap: 12 }}>
              <div>
                <Label>{t('hrShifts.schedule.employee')}</Label>
                <Select
                  value={editing.staffId ?? ''}
                  onChange={(e) => setEditing({ ...editing, staffId: Number(e.target.value) })}
                >
                  <option value="">{t('hrShifts.schedule.selectPlaceholder')}</option>
                  {staff?.map((s) => (
                    <option key={s.id} value={s.id}>
                      {s.name}
                    </option>
                  ))}
                </Select>
              </div>
              <div
                style={{
                  display: 'grid',
                  gridTemplateColumns: isMobile ? '1fr' : '1fr 1fr',
                  gap: 10,
                }}
              >
                <div>
                  <Label guide="hr.schedule.shift">{t('hrShifts.schedule.start')}</Label>
                  <Input
                    type="time"
                    value={editing.start ?? ''}
                    onChange={(e) => setEditing({ ...editing, start: e.target.value })}
                  />
                </div>
                <div>
                  <Label>{t('hrShifts.schedule.end')}</Label>
                  <Input
                    type="time"
                    value={editing.end ?? ''}
                    onChange={(e) => setEditing({ ...editing, end: e.target.value })}
                  />
                </div>
              </div>
              <div>
                <Label>{t('hrShifts.schedule.color')}</Label>
                <div style={{ display: 'flex', gap: 6 }}>
                  {ROLE_COLORS.map((c) => (
                    <button
                      key={c}
                      aria-label={`${t('hrShifts.schedule.color')} ${c}`}
                      aria-pressed={editing.color === c}
                      type="button"
                      onClick={() => setEditing({ ...editing, color: c })}
                      style={{
                        width: 28,
                        height: 28,
                        borderRadius: 8,
                        border:
                          editing.color === c ? `2px solid ${c}` : '1px solid var(--hr-border)',
                        background: c,
                        cursor: 'pointer',
                      }}
                    />
                  ))}
                  <input
                    type="color"
                    aria-label={t('hrShifts.schedule.color')}
                    value={editing.color || ROLE_COLORS[0]}
                    onChange={(event) => setEditing({ ...editing, color: event.target.value })}
                  />
                </div>
              </div>
              <div style={{ display: 'flex', gap: 8, justifyContent: 'flex-end' }}>
                <Button variant="ghost" onClick={() => setModalOpen(false)}>
                  {t('hrShifts.schedule.cancel')}
                </Button>
                <Button variant="primary" onClick={saveShift} disabled={!staff || upsert.isPending}>
                  {t('hrShifts.schedule.saveShift')}
                </Button>
              </div>
            </div>
          )}
        </Modal>
      </div>
    </>
  );
};

export default Schedule;
