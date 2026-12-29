import { GuideBeside } from '../../../../shared/components/GuideBeside';
import { useEffect, useRef, useState } from 'react';
import { useInfiniteQuery } from '@tanstack/react-query';
import { useTranslation } from 'react-i18next';
import { createOneKitClient } from '@voxire/api';
import {
  canEffectiveAccess,
  canEffectiveAccessBusinessWide,
  canEffectiveAccessInScope,
} from '@voxire/permissions';
import { AuditServiceClient } from '@voxire/voxie/pos/audit/v1/client';
import type { AuditLog } from '@voxire/voxie/pos/audit/v1/types';
import { useUserStore } from '../../../../shared/stores/userStore';
import { buildCsv, downloadCsv } from '../../../../shared/lib/csv';
import { Button } from '../../../../shared/components/ui';
import type { RegisterLocationOption } from '../../shared/hooks/queries/useInsightsRegister';
import type { ResolvedRegisterContext } from './Register';
import { historyRange } from './registerDateRange';

const audit = createOneKitClient(AuditServiceClient, 'pos');
const permission = 'pos:history:view';

interface Props extends ResolvedRegisterContext {
  locationId: string;
  locations: RegisterLocationOption[];
}

export default function RegisterHistory(props: Props) {
  const user = useUserStore((state) => state.user);
  const access = user?.effectiveAccess;
  if (!access || !user?.businessId || !user.id) return null;
  if (String(user.businessId) !== access.businessId) return null;
  if (!access.apps.some((app) => app.appId === 'pos' && app.licensed && app.hasAccess)) return null;
  if (!canEffectiveAccess(access, permission, 'pos')) return null;
  const allowed = props.locationId
    ? canEffectiveAccessInScope(
        access,
        permission,
        {
          scopeType: 'pos_location',
          scopeId: props.locationId,
        },
        'pos'
      )
    : canEffectiveAccessBusinessWide(access, permission, 'pos');
  const identity = `${user.businessId}:${user.id}:${access.authorizationVersion}`;
  return (
    <HistoryPanel
      key={`${identity}:${allowed}:${props.locationId}:${props.from}:${props.to}:${props.timezone}`}
      {...props}
      businessId={access.businessId}
      identity={identity}
      allowed={allowed}
    />
  );
}

function HistoryPanel({
  from,
  to,
  timezone,
  locationId,
  locations,
  identity,
  allowed,
  businessId,
}: Props & { identity: string; allowed: boolean; businessId: string }) {
  const { t, i18n } = useTranslation();
  const [open, setOpen] = useState(false);
  const [exporting, setExporting] = useState(false);
  const [failed, setFailed] = useState(false);
  const active = useRef(false);
  useEffect(() => {
    active.current = true;
    return () => {
      active.current = false;
    };
  }, []);

  async function read(cursor: string) {
    if (!allowed) throw new Error('History unavailable');
    const page = await audit.listAudit({
      ...historyRange(from, to, timezone),
      locationId: locationId || undefined,
      cursor: cursor || undefined,
      limit: 100,
    });
    if (page.scope !== (locationId ? 'location' : 'business')) throw new Error('History scope');
    for (const row of page.logs ?? []) {
      if (row.businessId !== businessId) throw new Error('Unexpected business');
      // The audit service includes business-wide till settings at every location.
      const shared = row.branchId === '0' && row.action === 'device.settings_changed';
      if (locationId && row.branchId !== locationId && !shared)
        throw new Error('Unexpected location');
    }
    return page;
  }
  const query = useInfiniteQuery({
    queryKey: ['register-history', identity, locationId, from, to, timezone],
    enabled: open && allowed,
    initialPageParam: '',
    queryFn: ({ pageParam }) => read(pageParam),
    getNextPageParam: (page) => page.nextCursor || undefined,
    retry: false,
    gcTime: 0,
  });
  const entries = query.data?.pages.flatMap((page) => page.logs ?? []) ?? [];
  const location = (entry: AuditLog) =>
    entry.branchId === '0'
      ? t('insights.register.filters.allLocations')
      : locations.find((item) => item.id === entry.branchId)?.name || `#${entry.branchId}`;
  const employee = (entry: AuditLog) => entry.employeeName || `#${entry.employeeId}`;

  async function exportAll() {
    setExporting(true);
    setFailed(false);
    try {
      const rows = [
        [
          'id',
          'created_at',
          'location_id',
          'location',
          'terminal_id',
          'employee_id',
          'employee',
          'action',
          'entity_type',
          'entity_id',
          'reason',
          'note',
          'corrects_id',
        ],
      ];
      const seen = new Set<string>();
      let cursor = '';
      do {
        if (seen.has(cursor)) throw new Error('Repeated history cursor');
        seen.add(cursor);
        const page = await read(cursor);
        const current = useUserStore.getState().user;
        if (
          !active.current ||
          !current ||
          identity !==
            `${current.businessId}:${current.id}:${current.effectiveAccess?.authorizationVersion}`
        )
          return;
        for (const entry of page.logs ?? []) {
          rows.push(
            [
              entry.id,
              entry.createdAt,
              entry.branchId,
              location(entry),
              entry.terminalId,
              entry.employeeId,
              employee(entry),
              entry.action,
              entry.entityType,
              entry.entityId,
              entry.reason,
              entry.note,
              entry.correctsId,
            ].map((value) => value ?? '')
          );
        }
        cursor = page.nextCursor ?? '';
      } while (cursor);
      downloadCsv(`register-history-${from}-${to}.csv`, buildCsv(rows));
    } catch {
      setFailed(true);
    } finally {
      setExporting(false);
    }
  }

  return (
    <section className="space-y-3 rounded-xl border p-4" style={{ background: 'var(--hub-card)' }}>
      <div className="flex flex-wrap items-center justify-between gap-2">
        <GuideBeside guide="insights.register.history" className="gap-4 pe-5 min-h-11">
          <button
            type="button"
            className="min-h-11 text-sm font-semibold"
            aria-expanded={open}
            disabled={exporting}
            onClick={() => setOpen(!open)}
          >
            {open ? '−' : '+'} {t('insights.register.history.title')}
          </button>
        </GuideBeside>
        {open && allowed && entries.length > 0 && (
          <GuideBeside guide="insights.register.export" className="gap-4 pe-5 min-h-11">
            <Button disabled={exporting} onClick={() => void exportAll()}>
              {t(
                exporting
                  ? 'insights.register.history.exporting'
                  : 'insights.register.history.export'
              )}
            </Button>
          </GuideBeside>
        )}
      </div>
      {open && !allowed && <p>{t('insights.register.history.chooseLocation')}</p>}
      {open && allowed && (
        <>
          {failed && <p role="alert">{t('insights.register.history.exportFailed')}</p>}
          {query.isLoading && <p role="status">{t('common.loading')}</p>}
          {query.isError && (
            <div role="alert">
              {t('insights.register.history.failed')}
              <Button onClick={() => void query.refetch()}>{t('common.refresh')}</Button>
            </div>
          )}
          {query.isSuccess && !entries.length && <p>{t('insights.register.history.empty')}</p>}
          <ul className="divide-y text-sm [overflow-wrap:anywhere]">
            {entries.map((entry) => (
              <li key={entry.id} className="grid gap-1 py-3 sm:grid-cols-3">
                <time dateTime={entry.createdAt}>
                  {entry.createdAt &&
                    new Date(entry.createdAt).toLocaleString(i18n.language, { timeZone: timezone })}
                </time>
                <div>
                  <bdi>{location(entry)}</bdi> · <bdi>{employee(entry)}</bdi>
                </div>
                <div>
                  <strong>
                    <bdi>{entry.action}</bdi>
                  </strong>
                  {entry.reason && <p dir="auto">{entry.reason}</p>}
                  {entry.note && <p dir="auto">{entry.note}</p>}
                </div>
              </li>
            ))}
          </ul>
          {query.hasNextPage && (
            <Button disabled={query.isFetching} onClick={() => void query.fetchNextPage()}>
              {t('insights.register.history.more')}
            </Button>
          )}
        </>
      )}
    </section>
  );
}
