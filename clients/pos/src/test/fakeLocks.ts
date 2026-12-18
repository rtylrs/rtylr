type Task = () => Promise<unknown>;

/**
 * The browser's lock for one name at a time, as far as the till uses it: the
 * next holder starts when the one before has finished or failed.
 */
export function installFakeLocks(): void {
  const last = new Map<string, Promise<unknown>>();
  const request = (name: string, task: Task): Promise<unknown> => {
    const turn = (last.get(name) ?? Promise.resolve()).then(task, task);
    last.set(
      name,
      turn.catch(() => undefined)
    );
    return turn;
  };
  Object.defineProperty(navigator, 'locks', { configurable: true, value: { request } });
}

/** A browser that has no lock of its own. */
export function removeFakeLocks(): void {
  Object.defineProperty(navigator, 'locks', { configurable: true, value: undefined });
}
