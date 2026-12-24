const REMOVED = "removed";

/** Pages whose address ends in a key: whoever has the address can use it. */
const KEY_PAGE =
  /(^|[\s"'`(=,#]|:\/\/[^/\s"'`?#]+)(\/(?:invite|verify|t|pager\/t)\/)([^/?#\s"'`)]+)/g;

/** Routes of the API with a key in the middle: a pager ticket, a gift card. */
const KEY_ROUTE =
  /(\/pager\/v1\/public\/tickets\/|\/pos\/gift-card\/v1\/gift-cards\/)[^/?#\s"'`)]+/g;

const PARAMETER = /(^|[?&#;])([\w.[\]-]{1,64})=([^&#\s"'`<>]*)/g;

/** Parameters that work as a key, or say who somebody is. */
const PRIVATE_NAME =
  /token|secret|passw|signature|credential|ticket|email|phone|otp|jwt|(^|[_-])(code|key|sig|state|t|k)$/i;

const EMAIL_IN_PATH =
  /\/[^/?#\s"'`=&]+(?:@|%40)[^/?#\s"'`=&]+\.[a-z]{2,}(?=$|[/?#\s"'`)])/gi;
const EMAIL = /[^\s/?&=]+@[^\s/?&=]+\.[a-z]{2,}/i;

function cleanValue(name: string, value: string): string {
  if (value === "" || PRIVATE_NAME.test(name)) return value && REMOVED;
  let readable: string;
  try {
    readable = decodeURIComponent(value);
  } catch {
    return REMOVED;
  }
  // A value can be an address itself, as in `returnTo`.
  const cleaned = cleanAddresses(readable);
  if (cleaned !== readable) return encodeURIComponent(cleaned);
  return EMAIL.test(readable) ? REMOVED : value;
}

/**
 * Takes keys and emails out of the addresses in a text: a whole address, a
 * path, a query, or a message that quotes one. Everything else stays. A text
 * that cannot be cleaned is left out, so a report never fails on it.
 */
export function cleanAddresses(text: string): string {
  try {
    return clean(text);
  } catch {
    return REMOVED;
  }
}

function clean(text: string): string {
  return text
    .replace(PARAMETER, (_, before: string, name: string, value: string) => {
      return `${before}${name}=${cleanValue(name, value)}`;
    })
    .replace(KEY_PAGE, (whole, before: string, page: string, key: string) =>
      /^\d+$/.test(key) ? whole : `${before}${page}${REMOVED}`,
    )
    .replace(KEY_ROUTE, `$1${REMOVED}`)
    .replace(EMAIL_IN_PATH, `/${REMOVED}`);
}

function isPlainObject(value: unknown): value is Record<string, unknown> {
  if (typeof value !== "object" || value === null) return false;
  const prototype: unknown = Object.getPrototypeOf(value);
  return prototype === Object.prototype || prototype === null;
}

function cleanPart(part: unknown, done: Map<object, unknown>): unknown {
  if (typeof part === "string") return cleanAddresses(part);
  if (!Array.isArray(part) && !isPlainObject(part)) return part;
  const known = done.get(part);
  if (known) return known;
  if (Array.isArray(part)) {
    const list: unknown[] = [];
    done.set(part, list);
    for (const item of part) list.push(cleanPart(item, done));
    return list;
  }
  const copy: Record<string, unknown> = {};
  done.set(part, copy);
  for (const [name, value] of Object.entries(part)) {
    copy[cleanAddresses(name)] = cleanPart(value, done);
  }
  return copy;
}

/** A copy of a report with keys and emails taken out of every address in it. */
export function cleanReport<T extends object>(report: T): T {
  return cleanPart(report, new Map()) as T;
}
