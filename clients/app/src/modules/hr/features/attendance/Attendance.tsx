import React, { useMemo } from 'react';
import { pageTitle } from '../../shared/lib/pageTitle';
import { useTranslation } from 'react-i18next';
import { HelmetContainer } from '@voxire/components';
import { motion } from 'motion/react';
import { CalendarCheck } from 'lucide-react';
import { EmptyState } from '@voxire/ui';
import { useGetMyAttendance } from '../../shared/hooks/queries/useAttendance';
import type { AttendanceRecordPayload } from '@voxire/voxie/hr/attendance/v1/types';
import {
  SectionHeader,
  Card,
  Pill,
  QueryError,
  Skeleton,
  ACCENT,
} from '../../shared/components/ui';
import { isEmployeeProfileMissingError } from '../../shared/lib/employeeProfile';
import ClockInWidget from './ClockInWidget';

import { useBreaks } from '../../shared/hooks/useHrExtras';
import { elapsed } from '../../shared/lib/elapsed';

function formatTime(ms: number, language: string, reference: number): string {
  if (!Number.isFinite(ms)) return '—';
  const date = new Date(ms);
  return date.toLocaleString(language, {
    ...(date.toDateString() !== new Date(reference).toDateString()
      ? { dateStyle: 'medium', timeStyle: 'short' }
      : { hour: '2-digit', minute: '2-digit' }),
  });
}

const STATUS_COLORS: Record<string, string> = {
  present: 'var(--hr-status-approved)',
  absent: 'var(--hr-status-rejected)',
  partial: 'var(--hr-status-submitted)',
};

const Attendance = (): React.JSX.Element => {
  const { t, i18n } = useTranslation('hrCommon');
  const { data, isPending, isError, error, isFetching, refetch } = useGetMyAttendance({});
  const employeeProfileMissing = isError && isEmployeeProfileMissingError(error);

  const records = useMemo(() => data?.records ?? [], [data]);

  const {
    data: breaks = [],
    isError: breakError,
    isPending: loadingBreaks,
    refetch: retryBreaks,
  } = useBreaks({ enabled: records.length > 0 });
  // The breaks endpoint returns the newest 100 entries, including team members for managers.
  // A full page may omit entries tied at the oldest timestamp.
  const oldestBreak =
    breaks.length >= 100 ? Date.parse(breaks[breaks.length - 1]?.start ?? '') : -Infinity;
  const language = i18n.language;
  const activeRecord = useMemo((): AttendanceRecordPayload | undefined => {
    return records.find((r) => !r.clockOutAt);
  }, [records]);

  return (
    <>
      <HelmetContainer title={pageTitle(t('hrNav.attendance'))} />
      <div style={{ display: 'flex', flexDirection: 'column', gap: 16 }}>
        <SectionHeader
          guide="hr.attendance"
          title={t('hrAttendance.title')}
          subtitle={t('hrAttendance.subtitle')}
        />

        <ClockInWidget
          activeRecord={activeRecord}
          employeeProfileMissing={employeeProfileMissing}
        />

        <h3
          style={{
            fontSize: 14,
            fontWeight: 600,
            color: 'var(--hr-text)',
            margin: '8px 0 0',
          }}
        >
          {t('hrAttendance.history')}
        </h3>

        {employeeProfileMissing ? (
          <EmptyState
            icon={CalendarCheck}
            title={t('hrAttendance.noEmployeeProfileTitle')}
            description={t('hrAttendance.noEmployeeProfileDescription')}
          />
        ) : isError ? (
          <QueryError onRetry={() => refetch()} isRetrying={isFetching} />
        ) : isPending ? (
          <div style={{ display: 'flex', flexDirection: 'column', gap: 8 }}>
            <Skeleton height={56} />
            <Skeleton height={56} />
            <Skeleton height={56} />
            <Skeleton height={56} />
          </div>
        ) : records.length === 0 ? (
          <EmptyState
            icon={CalendarCheck}
            title={t('hrAttendance.emptyTitle')}
            description={t('hrAttendance.emptyDescription')}
            action={{ label: t('hrCommon.refresh'), onClick: () => refetch() }}
          />
        ) : (
          <Card style={{ padding: 0, overflowX: 'auto' }}>
            <table style={{ width: '100%', borderCollapse: 'collapse', fontSize: 12 }}>
              <thead>
                <tr style={{ background: 'var(--hr-hover)' }}>
                  {[
                    t('hrAttendance.table.date'),
                    t('hrAttendance.table.clockIn'),
                    t('hrAttendance.table.clockOut'),
                    t('hrAttendance.table.duration'),
                    t('hrAttendance.table.breaks'),
                    t('hrAttendance.table.method'),
                    t('hrAttendance.table.status'),
                  ].map((header) => (
                    <th
                      key={header}
                      style={{
                        textAlign: 'start',
                        padding: '10px 12px',
                        color: 'var(--hr-text-muted)',
                        fontWeight: 600,
                        textTransform: 'uppercase',
                        fontSize: 10,
                        letterSpacing: '0.05em',
                      }}
                    >
                      {header}
                    </th>
                  ))}
                </tr>
              </thead>
              <tbody>
                {records.map((record, idx) => {
                  const start = Number(record.clockInAt) * 1000;
                  const end = Number(record.clockOutAt) * 1000;
                  const incomplete = !(start - 1000 > oldestBreak);
                  const sessionBreaks = breaks.filter(
                    (b) =>
                      b.employeeId === Number(record.employeeId) &&
                      Date.parse(b.start) >= start - 1000 &&
                      (!record.clockOutAt ||
                        (b.end && Date.parse(b.end) <= end && Date.parse(b.start) <= end))
                  );
                  return (
                    <motion.tr
                      key={record.id}
                      initial={{ opacity: 0 }}
                      animate={{ opacity: 1 }}
                      transition={{ delay: idx * 0.02 }}
                      style={{ borderTop: idx > 0 ? '1px solid var(--hr-border)' : 'none' }}
                    >
                      <td style={{ padding: '12px', color: 'var(--hr-text)', fontWeight: 500 }}>
                        {new Date(start).toLocaleDateString(language, {
                          weekday: 'short',
                          month: 'short',
                          day: 'numeric',
                        })}
                      </td>
                      <td style={{ padding: '12px', color: 'var(--hr-text)' }}>
                        {formatTime(start, language, start)}
                        {record.isLate && (
                          <Pill color="var(--hr-error)" style={{ marginLeft: 6, fontSize: 9 }}>
                            {t('hrAttendance.late', { minutes: record.lateMinutes })}
                          </Pill>
                        )}
                      </td>
                      <td style={{ padding: '12px', color: 'var(--hr-text)' }}>
                        {record.clockOutAt ? formatTime(end, language, start) : '-'}
                      </td>
                      <td
                        style={{
                          padding: '12px',
                          color: ACCENT,
                          fontWeight: 600,
                        }}
                      >
                        {elapsed(start, end, language)}
                      </td>
                      <td style={{ padding: 12, color: 'var(--hr-text)' }}>
                        {breakError ? (
                          <button onClick={() => retryBreaks()}>{t('hrCommon.refresh')}</button>
                        ) : loadingBreaks ? (
                          <Skeleton height={16} />
                        ) : (
                          <>
                            {sessionBreaks.map((b) => (
                              <div key={b.id}>
                                <bdi>
                                  {formatTime(Date.parse(b.start), language, start)} –{' '}
                                  {b.end ? (
                                    <>
                                      {formatTime(Date.parse(b.end), language, start)} (
                                      {elapsed(Date.parse(b.start), Date.parse(b.end), language)})
                                    </>
                                  ) : (
                                    t('hrOperations.breakInProgress')
                                  )}
                                </bdi>
                              </div>
                            ))}
                            {incomplete ? (
                              <div>{t('hrAttendance.incompleteBreaks')}</div>
                            ) : (
                              !sessionBreaks.length && '—'
                            )}
                          </>
                        )}
                      </td>
                      <td style={{ padding: '12px', color: 'var(--hr-text-muted)' }}>
                        {t(`hrAttendance.methods.${record.clockInMethod}`)}
                      </td>
                      <td style={{ padding: '12px' }}>
                        <Pill
                          color={STATUS_COLORS[record.status ?? ''] ?? 'var(--hr-status-draft)'}
                        >
                          {t(`hrAttendance.statuses.${record.status}`)}
                        </Pill>
                      </td>
                    </motion.tr>
                  );
                })}
              </tbody>
            </table>
          </Card>
        )}
      </div>
    </>
  );
};

export default Attendance;
