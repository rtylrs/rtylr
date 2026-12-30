import { createOneKitClient } from '@voxire/api';
import { AuditServiceClient } from '@voxire/voxie/pos/audit/v1/client';
import { TerminalServiceClient } from '@voxire/voxie/pos/terminal/v1/client';
import { UserServiceClient } from '@voxire/voxie/pos/user/v1/client';
import {
  toHistoryPage,
  type HistoryGroup,
  type HistoryPage,
  type StaffMember,
} from '@voxire/utils/pos-history';
import { filterTerminalsForLocation } from '../login/locationSelection';
import { OPERATOR_TOKEN_HEADER } from '../../shared/services/api/operatorToken';

const auditClient = createOneKitClient(AuditServiceClient, 'pos');
const userClient = createOneKitClient(UserServiceClient, 'pos');
const terminalClient = createOneKitClient(TerminalServiceClient, 'pos');

/** The header a till sends its PIN employee's token in on a read. */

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

/** The instants a local calendar day starts and ends at, as RFC 3339. */
export function localDayRange(day: string): { from: string; to: string } {
  const [year, month, date] = day.split('-').map(Number);
  const start = new Date(year, month - 1, date);
  const end = new Date(year, month - 1, date + 1);
  return { from: start.toISOString(), to: end.toISOString() };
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
