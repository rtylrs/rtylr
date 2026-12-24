import { createOneKitClient } from '@voxire/api';
import { AuditServiceClient } from '@voxire/voxie/pos/audit/v1/client';
import type { AuditLog, ListAuditResponse } from '@voxire/voxie/pos/audit/v1/types';
import { TerminalServiceClient } from '@voxire/voxie/pos/terminal/v1/client';
import { UserServiceClient } from '@voxire/voxie/pos/user/v1/client';
import { filterTerminalsForLocation } from '../login/locationSelection';
import { OPERATOR_TOKEN_HEADER } from '../../shared/services/api/operatorToken';

const auditClient = createOneKitClient(AuditServiceClient, 'pos');
const userClient = createOneKitClient(UserServiceClient, 'pos');
const terminalClient = createOneKitClient(TerminalServiceClient, 'pos');

/** The header a till sends its PIN employee's token in on a read. */

/** Kinds of event the History can be filtered by. */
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

export interface HistoryQuery {
  locationId: number;
  /** Local calendar day, YYYY-MM-DD. */
  day: string;
  terminalId?: number | null;
  employeeId?: string | null;
  group?: HistoryGroup | null;
  cursor?: string | null;
  operatorToken?: string | null;
}

export interface HistoryPage {
  lines: HistoryLine[];
  nextCursor: string | null;
  scope: HistoryScope;
}

export interface StaffMember {
  userId: string;
  name: string;
}

/** The instants a local calendar day starts and ends at, as RFC 3339. */
export function localDayRange(day: string): { from: string; to: string } {
  const [year, month, date] = day.split('-').map(Number);
  const start = new Date(year, month - 1, date);
  const end = new Date(year, month - 1, date + 1);
  return { from: start.toISOString(), to: end.toISOString() };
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

function toLine(log: AuditLog): HistoryLine | null {
  if (!log.id || !log.action || !log.createdAt) return null;
  return {
    id: log.id,
    action: log.action,
    entityType: log.entityType ?? '',
    entityId: log.entityId ?? null,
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

export function toHistoryPage(res: ListAuditResponse): HistoryPage {
  return {
    lines: (res.logs ?? []).map(toLine).filter((line): line is HistoryLine => line !== null),
    nextCursor: res.nextCursor || null,
    scope: toScope(res.scope),
  };
}

function operatorHeaders(token: string | null | undefined): Record<string, string> | undefined {
  return token ? { [OPERATOR_TOKEN_HEADER]: token } : undefined;
}

export async function fetchHistoryPage(query: HistoryQuery): Promise<HistoryPage> {
  const { from, to } = localDayRange(query.day);
  const res = await auditClient.listAudit(
    {
      from,
      to,
      locationId: String(query.locationId),
      terminalId: query.terminalId ? String(query.terminalId) : undefined,
      employeeId: query.employeeId || undefined,
      group: query.group || undefined,
      cursor: query.cursor || undefined,
      limit: 50,
    },
    { headers: operatorHeaders(query.operatorToken) }
  );
  return toHistoryPage(res);
}

/** The people who work at this location, for the person filter. */
export async function fetchLocationStaff(
  locationId: number,
  operatorToken?: string | null
): Promise<StaffMember[]> {
  const members: StaffMember[] = [];
  for (let page = 1; ; page++) {
    const res = await userClient.listRegisterStaff(
      { locationId: String(locationId), page, pageSize: 200 },
      { headers: operatorHeaders(operatorToken) }
    );
    for (const member of res.staff ?? []) {
      if (member.userId && member.name) {
        members.push({ userId: member.userId, name: member.name.trim() });
      }
    }
    if (!res.hasMore) return members;
  }
}

/** The location's registers by id, so a line can name its register. */
export async function fetchLocationTerminalNames(locationId: number): Promise<Map<string, string>> {
  const data = await terminalClient.listTerminals({});
  const names = new Map<string, string>();
  for (const terminal of filterTerminalsForLocation(data.terminals ?? [], locationId)) {
    if (terminal.name) names.set(String(terminal.id), terminal.name);
  }
  return names;
}
