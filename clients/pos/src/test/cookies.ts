/**
 * Removes every cookie the page can read, at once. Only the 1970 Expires
 * clears them: happy-dom keeps a cookie cleared with Max-Age=0 readable until
 * the clock moves on, so a fast test would still read it.
 */
export function clearCookies(): void {
  if (typeof document === 'undefined') return;

  const names = new Set(
    document.cookie
      .split(';')
      .map((cookie) => cookie.split('=')[0]?.trim())
      .filter((name): name is string => Boolean(name))
  );
  for (const name of names) {
    document.cookie = `${name}=; Expires=Thu, 01 Jan 1970 00:00:00 GMT`;
    document.cookie = `${name}=; Expires=Thu, 01 Jan 1970 00:00:00 GMT; path=/`;
    document.cookie = `${name}=; Expires=Thu, 01 Jan 1970 00:00:00 GMT; Path=/`;
  }
}
