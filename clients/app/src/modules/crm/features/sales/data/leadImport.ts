import type {
  ImportLeadRow,
  ImportLeadRowResult,
  ImportLeadRowsBody,
  ImportLeadRowsResponse,
  LeadFields,
  LeadImport,
} from '@voxire/voxie/crm/sales/v1/types';
import { decimalSeparator, readExactAmount } from '../../../../../shared/lib/amountText';

/** Columns a spreadsheet can map onto. Full name is split into first and last. */
export const IMPORT_FIELDS = [
  'fullName',
  'firstName',
  'lastName',
  'jobTitle',
  'email',
  'phone',
  'companyName',
  'website',
  'linkedin',
  'industry',
  'size',
  'city',
  'country',
  'source',
  'value',
  'notes',
] as const;
export type ImportField = (typeof IMPORT_FIELDS)[number];

/** Field -> column index in the file; unmapped fields are absent. */
export type ColumnMapping = Partial<Record<ImportField, number>>;

// Header spellings people use, normalized (see normalizeHeader), in English,
// French and Arabic. Order matters: earlier fields claim a column first.
const SYNONYMS: Record<ImportField, string[]> = {
  firstName: ['firstname', 'first', 'givenname', 'forename', 'prenom', 'الاسمالاول', 'الاسمالأول'],
  lastName: [
    'lastname',
    'last',
    'surname',
    'familyname',
    'nomdefamille',
    'اسمالعائلة',
    'العائلة',
    'الكنية',
  ],
  fullName: [
    'name',
    'fullname',
    'contact',
    'contactname',
    'person',
    'nomcomplet',
    'nom',
    'الاسم',
    'الاسمالكامل',
  ],
  jobTitle: [
    'title',
    'jobtitle',
    'position',
    'role',
    'poste',
    'fonction',
    'titre',
    'المسمىالوظيفي',
    'الوظيفة',
  ],
  email: [
    'email',
    'emailaddress',
    'mail',
    'courriel',
    'adresseemail',
    'البريد',
    'البريدالالكتروني',
    'البريدالإلكتروني',
  ],
  phone: [
    'phone',
    'phonenumber',
    'mobile',
    'tel',
    'telephone',
    'cell',
    'cellphone',
    'whatsapp',
    'portable',
    'الهاتف',
    'رقمالهاتف',
    'الجوال',
    'الموبايل',
  ],
  companyName: [
    'company',
    'companyname',
    'organization',
    'organisation',
    'business',
    'account',
    'entreprise',
    'societe',
    'الشركة',
    'المؤسسة',
  ],
  website: ['website', 'web', 'url', 'site', 'domain', 'siteweb', 'siteinternet', 'الموقع'],
  linkedin: ['linkedin', 'linkedinurl', 'linkedinprofile', 'profillinkedin'],
  industry: ['industry', 'sector', 'secteur', 'industrie', 'القطاع', 'المجال'],
  size: [
    'size',
    'companysize',
    'employees',
    'headcount',
    'taille',
    'effectif',
    'الحجم',
    'عددالموظفين',
  ],
  city: ['city', 'town', 'ville', 'المدينة'],
  country: ['country', 'pays', 'البلد', 'الدولة'],
  source: ['source', 'leadsource', 'origine', 'المصدر'],
  value: [
    'value',
    'dealvalue',
    'amount',
    'budget',
    'revenue',
    'montant',
    'valeur',
    'القيمة',
    'المبلغ',
  ],
  notes: ['notes', 'note', 'comments', 'comment', 'description', 'remarques', 'ملاحظات'],
};

/** Lowercase, accents dropped, letters and digits only. */
export function normalizeHeader(header: string): string {
  return header
    .normalize('NFD')
    .replace(/[̀-ͯ]/g, '')
    .toLowerCase()
    .replace(/[^\p{L}\p{N}]/gu, '');
}

const NORMALIZED_SYNONYMS = Object.fromEntries(
  Object.entries(SYNONYMS).map(([field, names]) => [field, new Set(names.map(normalizeHeader))])
) as Record<ImportField, Set<string>>;

const GUESS_ORDER: ImportField[] = [
  'firstName',
  'lastName',
  'email',
  'phone',
  'companyName',
  'jobTitle',
  'website',
  'linkedin',
  'industry',
  'size',
  'city',
  'country',
  'source',
  'value',
  'notes',
  'fullName',
];

/** Maps each field to the first unclaimed column whose header names it. */
export function guessMapping(headers: string[]): ColumnMapping {
  const normalized = headers.map(normalizeHeader);
  const claimed = new Set<number>();
  const mapping: ColumnMapping = {};
  for (const field of GUESS_ORDER) {
    if (field === 'fullName' && mapping.firstName !== undefined) continue;
    const index = normalized.findIndex(
      (header, column) => !claimed.has(column) && NORMALIZED_SYNONYMS[field].has(header)
    );
    if (index >= 0) {
      mapping[field] = index;
      claimed.add(index);
    }
  }
  return mapping;
}

/** Whether the mapping can name a lead: a company or a person. */
export function mappingNamesLead(mapping: ColumnMapping): boolean {
  return (
    mapping.companyName !== undefined ||
    mapping.fullName !== undefined ||
    mapping.firstName !== undefined ||
    mapping.lastName !== undefined
  );
}

// Currencies as people write them beside an amount. Any other word may change the amount, as in
// "2k" or "5 MIO", so the amount is refused.
const CURRENCY_WORDS = [
  ...['DH', 'DHS', 'DT', 'DA', 'LL', 'SR', 'QR', 'KD', 'BD', 'CFA', 'FCFA'],
  ...['دولار', 'يورو', 'ليرة', 'دينار', 'درهم', 'ريال', 'جنيه'],
];
// A sign ($, US$), a code (USD), a word from the list or an abbreviation with dots (L.L., د.إ).
const CURRENCY = String.raw`[A-Z]{0,3}\p{Sc}|[A-Z]{3}|${CURRENCY_WORDS.join('|')}|\p{L}\.\s?\p{L}\.?`;
const WITH_CURRENCY = new RegExp(
  String.raw`^(?:(?<before>${CURRENCY})\s*)?(?<amount>[\p{Nd}.,٫٬\s]+?)(?:\s*(?<after>${CURRENCY}))?$`,
  'u'
);
const currencyNames = new Intl.DisplayNames('en', { type: 'currency', fallback: 'none' });

function amountWithoutCurrency(cell: string): string {
  const { before, amount, after } = WITH_CURRENCY.exec(cell.trim())?.groups ?? {};
  const isCurrency = (text?: string) =>
    !text ||
    !/^[A-Z]{3}$/.test(text) ||
    CURRENCY_WORDS.includes(text) ||
    currencyNames.of(text) !== undefined;
  return amount !== undefined && isCurrency(before) && isCurrency(after) ? amount.trim() : cell;
}

/** The amount with two decimals, or undefined when the cell does not say it clearly. */
function readValue(cell: string, decimal: string): string | undefined {
  return readExactAmount(amountWithoutCurrency(cell), 2, decimal);
}

/**
 * The decimal mark of the value column. A file does not have to be in the language of the screen:
 * one amount like "8,50" in the column means that "1,500" can be one and a half there too.
 */
export function valueDecimal(rows: string[][], mapping: ColumnMapping, language: string): string {
  const { value } = mapping;
  const writesComma =
    value !== undefined &&
    rows.some((row) => /\d,\d{1,2}$/.test(amountWithoutCurrency(row[value] ?? '')));
  return writesComma ? ',' : decimalSeparator(language);
}

export interface UnreadValue {
  /** The row's line in the file (the header is line 1). */
  line: number;
  typed: string;
}

/** The cells of the value column that hold something nobody can read for sure. */
export function unreadValues(
  rows: string[][],
  mapping: ColumnMapping,
  decimal: string
): UnreadValue[] {
  const { value } = mapping;
  if (value === undefined) return [];
  return rows.flatMap((row, index) => {
    const typed = (row[value] ?? '').trim();
    return typed && readValue(typed, decimal) === undefined ? [{ line: index + 2, typed }] : [];
  });
}

/** One file row as lead fields. A value nobody can read is left out: see `unreadValues`. */
export function rowToLead(
  row: string[],
  mapping: ColumnMapping,
  billing: string,
  decimal: string
): LeadFields {
  const cell = (field: ImportField) => {
    const index = mapping[field];
    return index === undefined ? '' : (row[index] ?? '').trim();
  };
  let firstName = cell('firstName');
  let lastName = cell('lastName');
  const fullName = cell('fullName');
  if (fullName && !firstName && !lastName) {
    const space = fullName.indexOf(' ');
    firstName = space === -1 ? fullName : fullName.slice(0, space);
    lastName = space === -1 ? '' : fullName.slice(space + 1).trim();
  }
  return {
    firstName,
    lastName,
    jobTitle: cell('jobTitle'),
    email: cell('email'),
    phone: cell('phone'),
    companyName: cell('companyName'),
    website: cell('website'),
    linkedin: cell('linkedin'),
    industry: cell('industry'),
    size: cell('size'),
    city: cell('city'),
    country: cell('country'),
    source: cell('source'),
    value: readValue(cell('value'), decimal),
    billing,
    notes: cell('notes'),
  };
}

export interface ImportOptions {
  fileName: string;
  duplicates: 'skip' | 'fill';
  assignedTo?: string;
  source: string;
  billing: string;
  /** The decimal mark of the value column. */
  decimal: string;
  /** Rows that stay out of the import, each with its reason. They count as failed. */
  kept?: ImportFailure[];
}

export interface ImportProgress {
  importId?: string;
  sent: number;
  total: number;
  created: number;
  updated: number;
  skipped: number;
  failed: number;
}

export interface ImportFailure {
  /** The row's line in the file (the header is line 1). */
  line: number;
  error: string;
}

export interface ImportTransport {
  start: (fileName: string, totalRows: number) => Promise<LeadImport>;
  send: (id: string, body: ImportLeadRowsBody) => Promise<ImportLeadRowsResponse>;
  finish: (id: string) => Promise<unknown>;
}

export const CHUNK_SIZE = 500;
const RETRIES = 3;

async function withRetries<T>(run: () => Promise<T>, signal?: AbortSignal): Promise<T> {
  let lastError: unknown;
  for (let attempt = 0; attempt < RETRIES; attempt += 1) {
    if (signal?.aborted) throw new DOMException('Import cancelled', 'AbortError');
    try {
      return await run();
    } catch (error) {
      lastError = error;
      const status = (error as { statusCode?: number } | null)?.statusCode;
      // A rejected request will be rejected again; only transient failures retry.
      if (status !== undefined && status < 500 && status !== 429) throw error;
      await new Promise((resolve) => setTimeout(resolve, 500 * 2 ** attempt));
    }
  }
  throw lastError;
}

/**
 * Imports a file's data rows in chunks, reporting progress after each one and
 * collecting the rows the server rejected. Stops between chunks when the
 * signal aborts; the rows already sent stay imported.
 */
export async function runLeadImport(
  rows: string[][],
  mapping: ColumnMapping,
  options: ImportOptions,
  transport: ImportTransport,
  onProgress: (progress: ImportProgress) => void,
  signal?: AbortSignal
): Promise<{ progress: ImportProgress; failures: ImportFailure[] }> {
  const { kept = [] } = options;
  const keptLines = new Set(kept.map(({ line }) => line));
  const ready = rows
    .map((row, index) => ({ row, line: index + 2 }))
    .filter(({ line }) => !keptLines.has(line));
  const progress: ImportProgress = {
    sent: kept.length,
    total: rows.length,
    created: 0,
    updated: 0,
    skipped: 0,
    failed: kept.length,
  };
  const failures: ImportFailure[] = [...kept];
  const started = await withRetries(() => transport.start(options.fileName, ready.length), signal);
  const id = started.id ?? '';
  progress.importId = id;
  onProgress({ ...progress });

  for (let offset = 0; offset < ready.length; offset += CHUNK_SIZE) {
    if (signal?.aborted) break;
    const chunk: ImportLeadRow[] = ready
      .slice(offset, offset + CHUNK_SIZE)
      .map(({ row, line }) => ({
        row: line,
        lead: rowToLead(row, mapping, options.billing, options.decimal),
      }));
    const response = await withRetries(
      () =>
        transport.send(id, {
          rows: chunk,
          duplicates: options.duplicates,
          assignedTo: options.assignedTo,
          source: options.source,
        }),
      signal
    );
    for (const result of response.results ?? []) countResult(progress, failures, result);
    progress.sent += chunk.length;
    onProgress({ ...progress });
  }
  await withRetries(() => transport.finish(id));
  failures.sort((a, b) => a.line - b.line);
  return { progress, failures };
}

function countResult(
  progress: ImportProgress,
  failures: ImportFailure[],
  result: ImportLeadRowResult
): void {
  switch (result.outcome) {
    case 'created':
      progress.created += 1;
      break;
    case 'updated':
      progress.updated += 1;
      break;
    case 'skipped':
      progress.skipped += 1;
      break;
    default:
      progress.failed += 1;
      failures.push({ line: result.row ?? 0, error: result.error || 'rejected' });
  }
}
