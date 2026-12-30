/** Kinds of event the POS History can be filtered by. */
export const HISTORY_GROUPS = [
  'order',
  'register',
  'cash',
  'customer',
  'people',
  'stock',
  'device',
  'print',
] as const;
export type HistoryGroup = (typeof HISTORY_GROUPS)[number];

/** What the server let the reader see. */
export type HistoryScope = 'own' | 'location' | 'business';

export interface HistoryLine {
  id: string;
  action: string;
  entityType: string;
  entityId: string | null;
  /** The location, or null when the event belongs to the whole business. */
  locationId: string | null;
  terminalId: string | null;
  employeeId: string;
  employeeName: string | null;
  reason: string | null;
  note: string | null;
  before: Record<string, unknown> | null;
  after: Record<string, unknown> | null;
  correctsId: string | null;
  createdAt: string;
}

export interface HistoryPage {
  lines: HistoryLine[];
  nextCursor: string | null;
  scope: HistoryScope;
}

/** A line as the contract sends it, with the fields a History screen reads. */
export interface WireLine {
  id?: string;
  action?: string;
  entityType?: string;
  entityId?: string;
  branchId?: string;
  terminalId?: string;
  employeeId?: string;
  employeeName?: string;
  reason?: string;
  note?: string;
  beforeState?: string;
  afterState?: string;
  correctsId?: string;
  createdAt?: string;
}

export interface WirePage {
  logs?: WireLine[];
  nextCursor?: string;
  scope?: string;
}

function parseState(raw: string | undefined): Record<string, unknown> | null {
  if (!raw) return null;
  try {
    const value: unknown = JSON.parse(raw);
    return value && typeof value === 'object' && !Array.isArray(value)
      ? (value as Record<string, unknown>)
      : null;
  } catch {
    return null;
  }
}

function toLine(log: WireLine): HistoryLine | null {
  if (!log.id || !log.action || !log.createdAt) return null;
  return {
    id: log.id,
    action: log.action,
    entityType: log.entityType ?? '',
    entityId: log.entityId ?? null,
    locationId: log.branchId && log.branchId !== '0' ? log.branchId : null,
    terminalId: log.terminalId ?? null,
    employeeId: log.employeeId ?? '',
    employeeName: log.employeeName?.trim() || null,
    reason: log.reason ?? null,
    note: log.note ?? null,
    before: parseState(log.beforeState),
    after: parseState(log.afterState),
    correctsId: log.correctsId ?? null,
    createdAt: log.createdAt,
  };
}

function toScope(value: string | undefined): HistoryScope {
  return value === 'location' || value === 'business' ? value : 'own';
}

export function toHistoryPage(res: WirePage): HistoryPage {
  return {
    lines: (res.logs ?? []).map(toLine).filter((line): line is HistoryLine => line !== null),
    nextCursor: res.nextCursor || null,
    scope: toScope(res.scope),
  };
}
