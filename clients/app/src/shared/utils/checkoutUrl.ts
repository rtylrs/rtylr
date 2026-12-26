export const CHECKOUT_HOSTS = ['whop.com', 'sandbox.whop.com'] as const;

const MAX_URL_LENGTH = 2048;

/** True only for https URLs on exactly one of the Whop checkout hosts. */
export function isAllowedCheckoutUrl(raw: unknown): raw is string {
  if (typeof raw !== 'string' || raw.length === 0 || raw.length > MAX_URL_LENGTH) return false;
  let url: URL;
  try {
    url = new URL(raw);
  } catch {
    return false;
  }
  if (url.username || url.password || url.port || !/^\/checkout\/[^/]+/.test(url.pathname))
    return false;
  if (url.protocol !== 'https:') return false;
  const host = url.hostname.toLowerCase();
  return (CHECKOUT_HOSTS as readonly string[]).includes(host);
}
