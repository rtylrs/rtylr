const inFlight = new Map<string, Promise<unknown>>();

export const isDraining = (key: string): boolean => inFlight.has(key);

/**
 * Runs `fn` under an exclusive per-key guard. While a drain for `key` is in
 * flight, concurrent triggers (online event, reconnect broadcast, manual
 * flush) share the running promise instead of snapshotting the queue again
 * and POSTing duplicate entries.
 */
export function runExclusiveDrain<T>(key: string, fn: () => Promise<T>): Promise<T> {
  const existing = inFlight.get(key);
  if (existing) return existing as Promise<T>;
  const promise = fn().finally(() => {
    inFlight.delete(key);
  });
  inFlight.set(key, promise);
  return promise;
}

/** Like `runExclusiveDrain`, but waits for a running one and then runs `fn` itself. */
export async function runNextDrain<T>(key: string, fn: () => Promise<T>): Promise<T> {
  while (inFlight.has(key)) await inFlight.get(key)?.catch(() => undefined);
  return runExclusiveDrain(key, fn);
}
