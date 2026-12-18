export const SEND_LIMIT_MS = 60_000;

class NoAnswerInTimeError extends Error {
  constructor() {
    super('The server did not answer in time');
    this.name = 'NoAnswerInTimeError';
  }
}

/**
 * Stops waiting for a request after `limitMs`. The client has no time limit of
 * its own, and the queues send one thing at a time, so a single request that
 * never ends would hold back everything behind it.
 */
export async function withinLimit<T>(request: Promise<T>, limitMs = SEND_LIMIT_MS): Promise<T> {
  let timer: ReturnType<typeof setTimeout> | undefined;
  const limit = new Promise<never>((_resolve, reject) => {
    timer = setTimeout(() => reject(new NoAnswerInTimeError()), limitMs);
  });
  try {
    return await Promise.race([request, limit]);
  } finally {
    clearTimeout(timer);
  }
}
