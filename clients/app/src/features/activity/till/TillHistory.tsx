import { GuideBeside } from '../../../shared/components/GuideBeside';
import React, { useEffect, useMemo, useRef, useState } from 'react';
import { useTranslation } from 'react-i18next';
import { useSearch } from '@tanstack/react-router';
import { HelmetContainer } from '@voxire/components';
import { useDebounce } from '@voxire/utils';
import { Download, Printer, ScrollText } from 'lucide-react';
import { toast } from 'sonner';
import { EmptyState } from '../../../shared/components/dash/EmptyState';
import { PageHeader } from '../../../shared/components/dash/PageHeader';
import { SkeletonList } from '../../../shared/components/dash';
import { Button } from '../../../shared/components/ui';
import { useBusinessLocations } from '../../../shared/hooks/queries/useBusinessLocations';
import { useAcceptedCurrencies } from '../../../shared/hooks/queries/useCurrencies';
import { downloadCsv } from '../../../shared/lib/csv';
import { useUserStore } from '../../../shared/stores/userStore';
import { ActivityTabs } from '../ActivityTabs';
import { historyLocations } from './access';
import { buildReportCsv, type ExportReport } from './exportReport';
import { defaultFilters, filterProblem, isNarrowed, toRequest } from './filters';
import {
  FiltersNotAppliedError,
  ReaderChangedError,
  SearchTooLongError,
  readForExport,
  uniqueLines,
  type ExportedLines,
} from './historyPages';
import { filtersFromSearch } from './search';
import { TillHistoryFilters } from './TillHistoryFilters';
import { TillHistoryPrint } from './TillHistoryPrint';
import { TillLineRecord } from './TillLineRecord';
import { TillLineRow } from './TillLineRow';
import { toTillLine, type LineNames } from './tillLine';
import { useTillWords } from './tillWords';
import { useRegisters, useTillHistory } from './useTillHistory';

const TYPING_DELAY_MS = 400;

/** Who reads, so that a business switch or a changed grant is a different reader. */
function readerKey(user: ReturnType<typeof useUserStore.getState>['user']): string {
  const access = user?.effectiveAccess;
  return [user?.id, access?.businessId, access?.authorizationVersion].join(':');
}

const TillHistoryLines: React.FC<{ reader: string; granted: 'all' | string[] }> = ({
  reader,
  granted,
}) => {
  const { t } = useTranslation();
  const words = useTillWords();
  const { data: allLocations } = useBusinessLocations();
  const { data: accepted } = useAcceptedCurrencies();
  const allRegisters = useRegisters(reader);
  const search = useSearch({ from: '/business/audit/till' });
  const [chosen, setChosen] = useState(() => filtersFromSearch(search, granted));
  const [openId, setOpenId] = useState<string | null>(null);
  const [reading, setReading] = useState<number | null>(null);
  const [printing, setPrinting] = useState<ExportReport | null>(null);
  const run = useRef(0);
  useEffect(
    () => () => {
      run.current += 1;
    },
    []
  );

  const currencies = useMemo(() => (accepted ?? []).map(({ code }) => code), [accepted]);
  const filters = useMemo(
    () => ({ ...chosen, currency: chosen.currency || (currencies[0] ?? '') }),
    [chosen, currencies]
  );
  const settled = useDebounce(filters, TYPING_DELAY_MS);
  const problem = filterProblem(filters);
  const request = useMemo(() => (filterProblem(settled) ? null : toRequest(settled)), [settled]);
  const history = useTillHistory(reader, problem ? null : request);

  // Only the locations whose History this person may read are offered.
  const locations = useMemo(() => {
    const named = (allLocations ?? []).flatMap(({ id, name }) =>
      id ? [{ id, name: name?.trim() || t('posHistory.locationNumber', { id }) }] : []
    );
    if (granted === 'all') return named;
    const names = new Map(named.map(({ id, name }) => [id, name]));
    return granted.map((id) => ({
      id,
      name: names.get(id) ?? t('posHistory.locationNumber', { id }),
    }));
  }, [allLocations, granted, t]);
  const names = useMemo<LineNames>(
    () => ({
      locations: new Map(locations.map(({ id, name }) => [id, name])),
      registers: new Map(allRegisters.flatMap(({ id, name }) => (name ? [[id, name]] : []))),
    }),
    [locations, allRegisters]
  );
  // Only registers at a location that is offered, and that is chosen when one is.
  const registers = allRegisters.flatMap(({ id, name, locationId }) => {
    const place = names.locations.get(locationId);
    if (!place || (filters.locationId && filters.locationId !== locationId)) return [];
    const register = name || t('posHistory.registerNumber', { id });
    return [{ id, name: filters.locationId ? register : `${register} \u00b7 ${place}` }];
  });
  const items = useMemo(
    () => uniqueLines(history.data?.pages ?? []).map((line) => toTillLine(line, names, words)),
    [history.data, names, words]
  );
  const scope = history.data?.pages[0]?.scope;
  const zone = new Intl.DateTimeFormat().resolvedOptions().timeZone;
  const busy = reading !== null || printing !== null;
  const narrowed = isNarrowed(filters);

  const report = ({ lines, complete }: ExportedLines): ExportReport => {
    const oldest = lines[lines.length - 1]?.createdAt;
    // The amounts as they were searched, not as they were typed.
    const { minAmount, maxAmount } = toRequest(filters);
    const amounts = [minAmount, maxAmount].some(Boolean)
      ? [
          minAmount && `${t('posHistory.minAmount')} ${minAmount}`,
          maxAmount && `${t('posHistory.maxAmount')} ${maxAmount}`,
          filters.currency,
        ]
      : [];
    const used = [
      filters.locationId
        ? (names.locations.get(filters.locationId) ?? filters.locationId)
        : t(granted === 'all' ? 'posHistory.allLocations' : 'posHistory.allYourLocations'),
      registers.find(({ id }) => id === filters.registerId)?.name,
      filters.kind &&
        t(
          filters.kind === 'flagged'
            ? 'posHistory.flaggedKind'
            : `posHistory.groups.${filters.kind}`
        ),
      filters.person.trim(),
      ...amounts,
    ].filter(Boolean);
    return {
      title: t('posHistory.title'),
      facts: [
        t('posHistory.export.range', { from: filters.fromDay, to: filters.toDay, zone }),
        t('posHistory.export.filters', { list: used.join(t('posHistory.listSeparator')) }),
        t('posHistory.export.made', { time: words.when(new Date().toISOString()) }),
      ],
      incomplete:
        complete || !oldest
          ? null
          : t('posHistory.export.incomplete', { count: lines.length, time: words.when(oldest) }),
      eventsNote: t('posHistory.export.events'),
      timeZone: zone,
      lines: lines.map((line) => toTillLine(line, names, words)),
    };
  };

  const startExport = async (hand: (made: ExportReport) => void): Promise<void> => {
    if (problem) return;
    const mine = (run.current += 1);
    const stopped = (): boolean => run.current !== mine;
    setReading(0);
    try {
      const read = await readForExport(
        toRequest(filters),
        () => !stopped() && readerKey(useUserStore.getState().user) === reader,
        setReading
      );
      if (read.lines.length === 0) toast.info(t('posHistory.export.none'));
      else hand(report(read));
    } catch (error) {
      if (stopped()) return;
      toast.error(
        t(
          error instanceof ReaderChangedError
            ? 'posHistory.export.changed'
            : error instanceof FiltersNotAppliedError
              ? 'posHistory.notFiltered'
              : error instanceof SearchTooLongError
                ? 'posHistory.tooLong'
                : 'posHistory.export.failed'
        )
      );
    } finally {
      if (!stopped()) setReading(null);
    }
  };

  const cancelExport = (): void => {
    run.current += 1;
    setReading(null);
  };

  const saveFile = (made: ExportReport): void => {
    const name = [
      t('posHistory.export.fileName'),
      filters.fromDay,
      filters.toDay,
      made.incomplete && t('posHistory.export.fileIncomplete'),
    ].filter(Boolean);
    downloadCsv(`${name.join('_')}.csv`, buildReportCsv(made, words));
    const count = made.lines.length;
    if (made.incomplete) toast.warning(t('posHistory.export.doneCut', { count }));
    else toast.success(t('posHistory.export.done', { count }));
  };

  const noExport = busy || problem !== null;
  return (
    <>
      <PageHeader
        title={t('posHistory.title')}
        description={t('posHistory.description')}
        actions={
          <>
            <GuideBeside guide="insights.register.export" className="gap-4 pe-5 min-h-11">
              <Button
                variant="outline"
                disabled={noExport}
                onClick={() => void startExport(saveFile)}
              >
                <Download aria-hidden="true" />
                {t('posHistory.export.spreadsheet')}
              </Button>
            </GuideBeside>
            <Button
              variant="outline"
              disabled={noExport}
              onClick={() => void startExport(setPrinting)}
            >
              <Printer aria-hidden="true" />
              {t('posHistory.export.print')}
            </Button>
          </>
        }
      />
      <ActivityTabs current="/audit/till" />
      <TillHistoryFilters
        filters={filters}
        onChange={(patch) => setChosen((current) => ({ ...current, ...patch }))}
        onClear={narrowed ? () => setChosen(defaultFilters()) : null}
        problem={problem}
        locations={locations}
        registers={registers}
        everyLocation={granted === 'all'}
        currencies={currencies}
        disabled={busy}
      />
      <p className="text-xs text-[var(--dash-text-dim)]">{t('posHistory.timeZone', { zone })}</p>
      {reading !== null && (
        <div className="flex flex-wrap items-center gap-3 text-sm text-[var(--dash-text)]">
          <span role="status">{t('posHistory.export.reading', { count: reading })}</span>
          <Button variant="secondary" size="sm" onClick={cancelExport}>
            {t('posHistory.cancel')}
          </Button>
        </div>
      )}
      {!problem && (
        <section
          aria-label={t('posHistory.title')}
          className="overflow-hidden rounded-xl border border-[var(--dash-border)] bg-[var(--dash-card)]"
        >
          {history.isPending ? (
            <div className="p-2">
              <SkeletonList rows={8} withAvatar={false} />
            </div>
          ) : history.isError && items.length === 0 ? (
            <div className="p-4" role="alert">
              <EmptyState
                icon={ScrollText}
                title={t('posHistory.loadFailed')}
                description={t(
                  history.error instanceof FiltersNotAppliedError
                    ? 'posHistory.notFiltered'
                    : history.error instanceof ReaderChangedError
                      ? 'posHistory.accessChanged'
                      : history.error instanceof SearchTooLongError
                        ? 'posHistory.tooLong'
                        : 'posHistory.loadFailedHint'
                )}
                action={{ label: t('posHistory.retry'), onClick: () => void history.refetch() }}
              />
            </div>
          ) : items.length === 0 ? (
            <div className="p-4">
              <EmptyState
                icon={ScrollText}
                title={t(narrowed ? 'posHistory.emptyFiltered' : 'posHistory.empty')}
              />
            </div>
          ) : (
            <ul className="divide-y divide-[var(--dash-border)] p-1">
              {items.map((item) => (
                <li key={item.line.id}>
                  <TillLineRow item={item} words={words} onOpen={() => setOpenId(item.line.id)} />
                </li>
              ))}
            </ul>
          )}
        </section>
      )}
      {!problem && items.length > 0 && (
        <div className="flex flex-wrap items-center justify-between gap-3">
          <p className="text-xs text-[var(--dash-text-dim)]">
            {t('posHistory.shown', { count: items.length })}
            {scope && ` \u00b7 ${t(`posHistory.scope.${scope}`)}`}
          </p>
          {history.isFetchNextPageError && (
            <p role="alert" className="text-sm text-[var(--dash-text)]">
              {t(
                history.error instanceof SearchTooLongError
                  ? 'posHistory.tooLong'
                  : 'posHistory.loadMoreFailed'
              )}
            </p>
          )}
          {history.hasNextPage && (
            <Button
              variant="secondary"
              disabled={history.isFetchingNextPage}
              onClick={() => void history.fetchNextPage()}
            >
              {t('posHistory.loadMore')}
            </Button>
          )}
        </div>
      )}
      <TillLineRecord
        item={items.find((item) => item.line.id === openId) ?? null}
        words={words}
        onClose={() => setOpenId(null)}
      />
      {printing && (
        <TillHistoryPrint
          report={printing}
          words={words}
          onDone={() => setPrinting(null)}
          onFail={() => {
            setPrinting(null);
            toast.error(t('posHistory.export.printFailed'));
          }}
        />
      )}
    </>
  );
};

/** What happened at the tills, for the locations the person may see. */
const TillHistory: React.FC = () => {
  const { t } = useTranslation();
  const user = useUserStore((state) => state.user);
  const granted = historyLocations(user?.effectiveAccess);
  const reader = readerKey(user);
  return (
    <>
      <HelmetContainer title={`${t('posHistory.title')} · rtylr`} />
      <div className="portal-management-page max-w-5xl space-y-5">
        {granted ? (
          <TillHistoryLines key={reader} reader={reader} granted={granted} />
        ) : (
          <>
            <PageHeader title={t('posHistory.title')} />
            <p className="text-sm text-[var(--dash-text-dim)]">{t('posHistory.noAccess')}</p>
          </>
        )}
      </div>
    </>
  );
};

export default TillHistory;
