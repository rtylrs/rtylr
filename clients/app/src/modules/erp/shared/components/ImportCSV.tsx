import { GuideBeside } from '../../../../shared/components/GuideBeside';
import React, { useRef, useState } from 'react';
import { Upload, FileText, X } from 'lucide-react';
import { toast } from 'sonner';

export interface CSVRow {
  /** Row number in the file, counting the header and empty rows. */
  number: number;
  values: Record<string, string>;
}

export interface ImportOutcome {
  saved: number;
  /** Rows that were not saved and stay in the dialog for the next import. */
  remaining: CSVRow[];
  /** What the person should know about this import. */
  notices?: string[];
  /** Something to check by hand. It stays on screen until the dialog is closed. */
  check?: string;
}

interface ImportCSVProps {
  onImport: (rows: CSVRow[]) => Promise<ImportOutcome>;
  expectedColumns?: string[];
}

// Quote-aware so exports from ExportButton (which quotes fields containing
// commas, quotes or newlines) can be re-imported without shifting columns.
function parseCSV(text: string): CSVRow[] {
  const records: Array<{ number: number; fields: string[] }> = [];
  let number = 0;
  let record: string[] = [];
  let field = '';
  let quoted = false;
  let fieldQuoted = false;

  const endField = (): void => {
    record.push(fieldQuoted ? field : field.trim());
    field = '';
    fieldQuoted = false;
  };

  const endRecord = (): void => {
    endField();
    number += 1;
    if (record.some((value) => value !== '')) records.push({ number, fields: record });
    record = [];
  };

  for (let i = 0; i < text.length; i += 1) {
    const char = text[i];
    if (quoted) {
      if (char === '"') {
        if (text[i + 1] === '"') {
          field += '"';
          i += 1;
        } else {
          quoted = false;
        }
      } else {
        field += char;
      }
      continue;
    }
    if (char === '"' && field.trim() === '') {
      quoted = true;
      fieldQuoted = true;
      field = '';
      continue;
    }
    if (char === ',') {
      endField();
      continue;
    }
    if (char === '\n' || char === '\r') {
      if (char === '\r' && text[i + 1] === '\n') i += 1;
      endRecord();
      continue;
    }
    field += char;
  }
  if (field !== '' || record.length > 0) endRecord();

  if (records.length < 2) return [];
  const headers = records[0].fields;
  return records.slice(1).map(({ number: rowNumber, fields }) => {
    const values: Record<string, string> = {};
    headers.forEach((h, i) => {
      values[h] = fields[i] ?? '';
    });
    return { number: rowNumber, values };
  });
}

const ImportCSV: React.FC<ImportCSVProps> = ({ onImport, expectedColumns }) => {
  const fileRef = useRef<HTMLInputElement>(null);
  const [preview, setPreview] = useState<CSVRow[] | null>(null);
  const [notices, setNotices] = useState<string[]>([]);
  const [checks, setChecks] = useState<string[]>([]);
  const [importing, setImporting] = useState(false);

  const close = (): void => {
    setPreview(null);
    setNotices([]);
    setChecks([]);
  };

  const handleFile = async (file: File) => {
    const text = await file.text();
    const rows = parseCSV(text);
    if (rows.length === 0) {
      toast.error('CSV is empty or invalid');
      return;
    }
    setPreview(rows);
  };

  const confirm = async (): Promise<void> => {
    if (!preview || importing) return;
    setImporting(true);
    try {
      const { saved, remaining, notices: found = [], check } = await onImport(preview);
      const nextChecks = check ? [...checks, check] : checks;
      if (remaining.length === 0 && found.length === 0 && !check) {
        toast.success(`Imported ${saved} rows`);
        if (nextChecks.length === 0) {
          close();
          return;
        }
      }
      setPreview(remaining);
      setNotices(found);
      setChecks(nextChecks);
    } catch (error) {
      toast.error(error instanceof Error ? error.message : 'Import failed');
    } finally {
      setImporting(false);
    }
  };

  return (
    <div>
      <input
        ref={fileRef}
        data-testid="csv-file-input"
        type="file"
        accept=".csv"
        className="hidden"
        onChange={(e) => {
          const file = e.target.files?.[0];
          // Lets the person choose the same file again after correcting it.
          e.target.value = '';
          if (file) handleFile(file);
        }}
      />
      <GuideBeside guide="erp.products.import" className="gap-4 pe-2 min-h-11">
        <button
          type="button"
          onClick={() => fileRef.current?.click()}
          className="flex items-center gap-1.5 px-3 py-1.5 rounded-lg text-xs font-medium"
          style={{
            background: 'var(--hub-hover)',
            color: 'var(--hub-text-muted)',
            border: '1px solid var(--hub-border)',
          }}
        >
          <Upload size={12} />
          Import CSV
        </button>
      </GuideBeside>
      {preview && (
        <div
          className="fixed inset-0 z-50 flex items-center justify-center p-6"
          style={{ background: 'var(--hub-overlay)' }}
        >
          <div
            className="w-full max-w-3xl rounded-xl p-5"
            style={{ background: 'var(--hub-card)', border: '1px solid var(--hub-border)' }}
          >
            <div className="flex items-center justify-between mb-3">
              <h3
                className="text-sm font-semibold flex items-center gap-2"
                style={{ color: 'var(--hub-text)' }}
              >
                <FileText size={14} /> Preview ({preview.length} rows)
              </h3>
              <button
                type="button"
                onClick={close}
                disabled={importing}
                className="flex items-center justify-center"
              >
                <X size={14} style={{ color: 'var(--hub-text-muted)' }} />
              </button>
            </div>
            {(checks.length > 0 || notices.length > 0) && (
              <div
                role="alert"
                className="mb-3 max-h-40 space-y-1 overflow-auto rounded-lg p-3 text-xs"
                style={{ color: 'var(--hub-text)', border: '1px solid var(--erp-danger)' }}
              >
                {[...checks, ...notices].map((line) => (
                  <p key={line}>{line}</p>
                ))}
              </div>
            )}
            {preview.length > 0 && (
              <div
                className="overflow-auto max-h-64 rounded-lg"
                style={{ border: '1px solid var(--hub-border)' }}
              >
                <table className="w-full text-xs">
                  <thead>
                    <tr style={{ background: 'var(--hub-hover)' }}>
                      {Object.keys(preview[0].values).map((k) => (
                        <th
                          key={k}
                          className="p-2 text-left font-semibold"
                          style={{ color: 'var(--hub-text-muted)' }}
                        >
                          {k}
                        </th>
                      ))}
                    </tr>
                  </thead>
                  <tbody>
                    {preview.slice(0, 10).map((row) => (
                      <tr key={row.number} style={{ borderTop: '1px solid var(--hub-border)' }}>
                        {Object.values(row.values).map((v, j) => (
                          <td key={j} className="p-2" style={{ color: 'var(--hub-text)' }}>
                            {v}
                          </td>
                        ))}
                      </tr>
                    ))}
                  </tbody>
                </table>
              </div>
            )}
            {expectedColumns && (
              <p className="text-[10px] mt-2" style={{ color: 'var(--hub-text-dim)' }}>
                Expected columns: {expectedColumns.join(', ')}
              </p>
            )}
            <div className="flex gap-2 justify-end mt-4">
              <button
                type="button"
                onClick={close}
                className="px-3 py-1.5 rounded-lg text-xs"
                style={{ background: 'var(--hub-hover)', color: 'var(--hub-text-muted)' }}
                disabled={importing}
              >
                Cancel
              </button>
              {preview.length > 0 && (
                <button
                  type="button"
                  onClick={confirm}
                  className="px-3 py-1.5 rounded-lg text-xs font-semibold"
                  style={{ background: 'var(--erp-accent)', color: 'var(--erp-accent-foreground)' }}
                  disabled={importing}
                >
                  {importing ? 'Importing…' : `Import ${preview.length} rows`}
                </button>
              )}
            </div>
          </div>
        </div>
      )}
    </div>
  );
};

export default ImportCSV;
