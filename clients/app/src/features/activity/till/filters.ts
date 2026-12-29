import type { ListAuditRequest } from '@voxire/voxie/pos/audit/v1/types';
import type { HistoryGroup } from '@voxire/utils/pos-history';
import { plainDecimal } from '../../../shared/lib/decimalInput';
import { toLocalIso } from '../../../shared/lib/dateUtils';
import { resolveMinorUnits } from '../../../shared/lib/minorUnits';

/** The kinds the server groups, and the lines it flagged itself. */
export type HistoryKind = HistoryGroup | 'flagged';

export interface TillHistoryFilters {
  /** Calendar days where the reader is, both included. */
  fromDay: string;
  toDay: string;
  /** A location id, or '' for every one the person may read. */
  locationId: string;
  /** A register id, or '' for every one. */
  registerId: string;
  kind: HistoryKind | '';
  person: string;
  minAmount: string;
  maxAmount: string;
  /** The currency the amounts are in. */
  currency: string;
}

const DAYS_SHOWN_FIRST = 7;

export function defaultFilters(currency = '', now = new Date()): TillHistoryFilters {
  const first = new Date(now.getFullYear(), now.getMonth(), now.getDate() - DAYS_SHOWN_FIRST + 1);
  return {
    fromDay: toLocalIso(first),
    toDay: toLocalIso(now),
    locationId: '',
    registerId: '',
    kind: '',
    person: '',
    minAmount: '',
    maxAmount: '',
    currency,
  };
}

/** Midnight at the start of a calendar day, or of the day after it. */
function midnight(day: string, daysLater = 0): string {
  const [year, month, date] = day.split('-').map(Number);
  return new Date(year, month - 1, date + daysLater).toISOString();
}

export type FilterProblem = 'days' | 'amount' | 'thousands' | 'range';

// What the server accepts: no sign, at most 15 digits and 3 decimals.
const AMOUNT = /^\d{1,15}(\.\d{1,3})?$/;

// "900,000" is no more 900 than it is 900000, so nobody guesses which was meant.
const THOUSANDS_COMMA = /,[\d٠-٩۰-۹]{3}\s*$/;
// Nor is "900.000", unless the currency's own amounts are written with three decimals.
const THREE_AFTER_A_DOT = /\.[\d٠-٩۰-۹]{3}\s*$/;

function mayBeThousands(amount: string, currency: string): boolean {
  return (
    THOUSANDS_COMMA.test(amount) ||
    (THREE_AFTER_A_DOT.test(amount) && resolveMinorUnits(currency) !== 3)
  );
}

export function filterProblem(filters: TillHistoryFilters): FilterProblem | null {
  if (filters.toDay < filters.fromDay) return 'days';
  const typed = [filters.minAmount, filters.maxAmount];
  const [min, max] = typed.map(plainDecimal);
  if ([min, max].some((amount) => amount !== '' && !AMOUNT.test(amount))) return 'amount';
  if (typed.some((amount) => mayBeThousands(amount, filters.currency))) return 'thousands';
  if (min !== '' && max !== '' && Number(max) < Number(min)) return 'range';
  return null;
}

/** One History request, without its page. Filters left empty are left out. */
export type HistoryRequest = Omit<Partial<ListAuditRequest>, 'cursor' | 'limit'> &
  Pick<ListAuditRequest, 'from' | 'to'>;

export function toRequest(filters: TillHistoryFilters): HistoryRequest {
  const min = plainDecimal(filters.minAmount);
  const max = plainDecimal(filters.maxAmount);
  const person = filters.person.trim();
  return {
    from: midnight(filters.fromDay),
    to: midnight(filters.toDay, 1),
    ...(filters.locationId && { locationId: filters.locationId }),
    ...(filters.registerId && { terminalId: filters.registerId }),
    ...(filters.kind === 'flagged' && { action: 'history.flagged' }),
    ...(filters.kind && filters.kind !== 'flagged' && { group: filters.kind }),
    ...(person && { person }),
    ...(min && { minAmount: min }),
    ...(max && { maxAmount: max }),
    ...((min || max) && { currency: filters.currency }),
  };
}

/** Whether anything besides the days narrows the lines. */
export function isNarrowed(filters: TillHistoryFilters): boolean {
  return Boolean(
    filters.locationId ||
    filters.registerId ||
    filters.kind ||
    filters.person.trim() ||
    filters.minAmount ||
    filters.maxAmount
  );
}
