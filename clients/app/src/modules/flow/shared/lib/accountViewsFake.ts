import type { AccountView, ViewChange, ViewScope } from './projectViewSync';

/**
 * Stands in for projectViewSync in component tests: an account held in memory
 * that this browser has already seen, so a screen draws at once. Use it with
 * `vi.mock('.../projectViewSync', () => import('.../accountViewsFake'))`.
 */
const views = new Map<string, unknown>();
let pending: Promise<void> | undefined;

const keyOf = ({ view, userId, projectId }: ViewScope): string => `${view}:${userId}:${projectId}`;

export const accountViews = {
  get: (key: string): unknown => views.get(key),
  set: (key: string, value: unknown): void => {
    views.set(key, value);
  },
  clear: (): void => {
    views.clear();
    pending = undefined;
  },
  /** A browser that has never seen the account, and an answer still on its way. */
  hold: (): (() => void) => {
    let release = (): void => undefined;
    pending = new Promise((resolve) => {
      release = () => resolve();
    });
    return release;
  },
};

export const readCachedView = (scope: ViewScope): AccountView | undefined =>
  pending ? undefined : { value: views.get(keyOf(scope)) };

export async function loadView(scope: ViewScope): Promise<AccountView> {
  await pending;
  return { value: views.get(keyOf(scope)) };
}

export function saveView(scope: ViewScope, { value }: ViewChange): void {
  accountViews.set(keyOf(scope), value);
}
