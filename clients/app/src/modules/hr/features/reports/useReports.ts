import { unwrap } from '@voxire/api';
import { useMutation } from '@tanstack/react-query';
import { hrApi } from '../../shared/services/hrApi';
import { reportPayloadSchema } from '../../shared/schemas/reports';
import type { ReportRequest, ReportPayload } from '../../shared/schemas/reports';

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
    const rows = Array.isArray(obj.rows) ? (obj.rows as Record<string, unknown>[]) : [];
    const columns = Array.isArray(obj.columns)
      ? obj.columns
      : rows.length > 0
        ? Object.keys(rows[0])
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
      rows,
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
