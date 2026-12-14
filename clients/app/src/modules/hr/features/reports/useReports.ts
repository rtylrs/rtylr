import { unwrap } from '@voxire/api';
import { useMutation } from '@tanstack/react-query';
import { hrApi } from '../../shared/services/hrApi';
import { reportPayloadSchema } from '../../shared/schemas/reports';
import type { ReportRequest, ReportPayload } from '../../shared/schemas/reports';

function snakeToCamel(key: string): string {
  return key.replace(/_([a-z0-9])/g, (_, ch: string) => ch.toUpperCase());
}

// hrTransport camel-cases JSON object keys on responses, leaving string entries
// inside `columns` as snake_case. Re-key each row against `columns` so every
// multi-word column (employee_count, employment_type, etc.) resolves cleanly
// regardless of whether the transport transformed the row keys.
function alignRowsToColumns(
  columns: string[],
  rows: Record<string, unknown>[]
): Record<string, unknown>[] {
  if (columns.length === 0 || rows.length === 0) return rows;
  return rows.map((row) => {
    const aligned: Record<string, unknown> = { ...row };
    for (const col of columns) {
      if (!(col in aligned)) {
        const camel = snakeToCamel(col);
        if (camel in row) {
          aligned[col] = row[camel];
        }
      }
    }
    return aligned;
  });
}

function normalizeReportResponse(raw: unknown, fallbackReportType: string): unknown {
  if (Array.isArray(raw)) {
    const rows = raw as Record<string, unknown>[];
    const columns = rows.length > 0 ? Object.keys(rows[0]) : [];
    return {
      reportType: fallbackReportType,
      generatedAt: Math.floor(Date.now() / 1000),
      columns,
      rows,
      summary: {},
    };
  }
  if (raw && typeof raw === 'object') {
    const obj = raw as Record<string, unknown>;
    const rawRows = Array.isArray(obj.rows) ? (obj.rows as Record<string, unknown>[]) : [];
    const columns = Array.isArray(obj.columns)
      ? obj.columns.filter((c): c is string => typeof c === 'string')
      : rawRows.length > 0
        ? Object.keys(rawRows[0])
        : [];
    return {
      reportType: obj.reportType ?? obj.report_type ?? fallbackReportType,
      generatedAt:
        typeof obj.generatedAt === 'number'
          ? obj.generatedAt
          : typeof obj.generated_at === 'number'
            ? obj.generated_at
            : Math.floor(Date.now() / 1000),
      columns,
      rows: alignRowsToColumns(columns, rawRows),
      summary: obj.summary ?? {},
    };
  }
  return raw;
}

export function useGenerateReport(): ReturnType<
  typeof useMutation<ReportPayload, Error, ReportRequest>
> {
  return useMutation({
    mutationFn: async (request: ReportRequest): Promise<ReportPayload> => {
      const body: Record<string, unknown> = {
        report_type: request.reportType,
        date_from: request.dateFrom,
        date_to: request.dateTo,
        format: request.format,
      };
      if (request.locationId !== undefined) body.location_id = request.locationId;
      if (request.departmentId !== undefined) body.department_id = request.departmentId;
      if (request.employeeId !== undefined) body.employee_id = request.employeeId;

      const res = await unwrap(hrApi.generateReport(body));
      return reportPayloadSchema.parse(normalizeReportResponse(res, request.reportType));
    },
  });
}
