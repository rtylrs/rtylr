import React, { useMemo, useState } from 'react';
import { useTranslation } from 'react-i18next';
import { CalendarDays, ChevronLeft, ChevronRight, Clock } from 'lucide-react';
import { EmptyState } from '@voxire/ui';
import { HelmetContainer } from '@voxire/components';
import { useMySchedule } from '../../shared/hooks/queries/useShifts';
import {
  addDays,
  formatDate,
  isToday,
  todayIso,
  weekStart as getWeekStart,
} from '../../shared/lib/dateUtils';
import { pageTitle } from '../../shared/lib/pageTitle';
import {
  Button,
  Card,
  Pill,
  QueryError,
  SectionHeader,
  Skeleton,
} from '../../shared/components/ui';

const STATUS_KEY: Record<string, string> = {
  scheduled: 'hrShifts.statuses.scheduled',
  in_progress: 'hrShifts.statuses.inProgress',
  completed: 'hrShifts.statuses.completed',
  no_show: 'hrShifts.statuses.noShow',
  cancelled: 'hrShifts.statuses.cancelled',
};

const MySchedule = (): React.JSX.Element => {
  const { t, i18n } = useTranslation('hrCommon');
  const [currentWeekStart, setCurrentWeekStart] = useState(() => getWeekStart(todayIso()));
  const { data, isLoading, isError, isFetching, refetch } = useMySchedule(currentWeekStart);

  const weekEnd = useMemo(() => addDays(currentWeekStart, 6), [currentWeekStart]);
  const shifts = data?.shifts ?? [];

  const locale = i18n.language || 'en-US';
  const weekLabel = t('hrShifts.weekOf', {
    start: formatDate(currentWeekStart, locale),
    end: formatDate(weekEnd, locale),
  });

  return (
    <>
      <HelmetContainer title={pageTitle(t('hrNav.mySchedule'))} />
      <div style={{ display: 'flex', flexDirection: 'column', gap: 20 }}>
        <SectionHeader
          guide="hr.my-schedule"
          title={t('hrNav.mySchedule')}
          subtitle={t('hrShifts.mySchedule.subtitle')}
          right={
            <div style={{ display: 'flex', alignItems: 'center', gap: 8 }}>
              <Button
                variant="secondary"
                aria-label={t('hrShifts.prevWeek')}
                onClick={() => setCurrentWeekStart((w) => addDays(w, -7))}
              >
                <ChevronLeft size={14} />
              </Button>
              <Button
                variant="secondary"
                onClick={() => setCurrentWeekStart(getWeekStart(todayIso()))}
              >
                {t('hrShifts.today')}
              </Button>
              <Button
                variant="secondary"
                aria-label={t('hrShifts.nextWeek')}
                onClick={() => setCurrentWeekStart((w) => addDays(w, 7))}
              >
                <ChevronRight size={14} />
              </Button>
            </div>
          }
        />

        <div style={{ fontSize: 13, fontWeight: 600, color: 'var(--hr-text-muted)' }}>
          {weekLabel}
        </div>

        {isError ? (
          <QueryError onRetry={() => refetch()} isRetrying={isFetching} />
        ) : isLoading ? (
          <div style={{ display: 'flex', flexDirection: 'column', gap: 8 }}>
            {[1, 2, 3].map((i) => (
              <Skeleton key={i} height={68} />
            ))}
          </div>
        ) : shifts.length === 0 ? (
          <EmptyState
            icon={CalendarDays}
            title={t('hrShifts.mySchedule.emptyTitle')}
            description={t('hrShifts.mySchedule.emptyDescription')}
            action={{ label: t('hrCommon.refresh'), onClick: () => refetch() }}
          />
        ) : (
          <div style={{ display: 'flex', flexDirection: 'column', gap: 8 }}>
            {shifts.map((shift) => {
              const statusKey = STATUS_KEY[shift.status];
              return (
                <Card
                  key={`${shift.source}-${shift.id}`}
                  style={{
                    display: 'flex',
                    alignItems: 'center',
                    justifyContent: 'space-between',
                    gap: 12,
                    borderInlineStart: `3px solid ${shift.color || 'var(--hr-accent)'}`,
                  }}
                >
                  <div style={{ display: 'flex', flexDirection: 'column', gap: 4, minWidth: 0 }}>
                    <div
                      style={{ display: 'flex', alignItems: 'center', gap: 8, flexWrap: 'wrap' }}
                    >
                      <span style={{ fontSize: 13, fontWeight: 700, color: 'var(--hr-text)' }}>
                        {formatDate(shift.date, locale)}
                      </span>
                      {isToday(shift.date) && (
                        <Pill color="var(--hr-accent)">{t('hrShifts.today')}</Pill>
                      )}
                      {shift.name && (
                        <span style={{ fontSize: 12, color: 'var(--hr-text-muted)' }}>
                          {shift.name}
                        </span>
                      )}
                    </div>
                    <div
                      style={{
                        display: 'flex',
                        alignItems: 'center',
                        gap: 6,
                        fontSize: 12,
                        color: 'var(--hr-text-muted)',
                      }}
                    >
                      <Clock size={12} />
                      <span>
                        {shift.startTime} - {shift.endTime}
                      </span>
                    </div>
                  </div>
                  <Pill
                    color={
                      shift.status === 'no_show'
                        ? 'var(--hr-shift-red)'
                        : 'var(--hr-status-approved)'
                    }
                  >
                    {statusKey ? t(statusKey) : shift.status}
                  </Pill>
                </Card>
              );
            })}
          </div>
        )}
      </div>
    </>
  );
};

export default MySchedule;
