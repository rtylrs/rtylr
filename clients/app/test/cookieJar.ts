/**
 * Gives `document.cookie` the behaviour of a browser's jar for one test: several
 * cookies at once, each name replaced on write and dropped when it expires.
 * Returns what puts the previous property back.
 */
export function installCookieJar(): () => void {
  const previous = Object.getOwnPropertyDescriptor(document, 'cookie');
  const jar = new Map<string, string>();

  Object.defineProperty(document, 'cookie', {
    configurable: true,
    get: () => [...jar].map(([name, value]) => `${name}=${value}`).join('; '),
    set: (written: string) => {
      const [pair, ...attributes] = written.split(';').map((part) => part.trim());
      const split = pair.indexOf('=');
      const name = pair.slice(0, split);
      const expired = attributes.some((attribute) => {
        const [key, value = ''] = attribute.split('=');
        if (key.toLowerCase() === 'max-age') return Number(value) <= 0;
        if (key.toLowerCase() === 'expires') return Date.parse(value) <= Date.now();
        return false;
      });
      if (expired) jar.delete(name);
      else jar.set(name, pair.slice(split + 1));
    },
  });

  return () => {
    if (previous) Object.defineProperty(document, 'cookie', previous);
    else Reflect.deleteProperty(document, 'cookie');
  };
}
