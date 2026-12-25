import { readTenantItem, removeTenantItem, writeTenantItem } from '@voxire/api';
import { projectV2 } from './clients';

/** The views the account keeps per project. The server accepts only these. */
export type ProjectView = 'board' | 'list-columns' | 'list-groups';

export interface ViewScope {
  view: ProjectView;
  userId: string;
  projectId: string;
}

/** What the account holds for a view. `value` is undefined when nothing was saved. */
export interface AccountView {
  value: unknown;
}

const scopeKey = ({ view, userId, projectId }: ViewScope): string =>
  `${view}:${userId}:${projectId}`;

// Not the names used before the account kept views: those held one browser's
// own choices, which must never come back (see removeOldViewKeys).
const cacheName = ({ view }: ViewScope): string => `flow:account-view:${view}`;

// Kept under the active business too. Without one, or with storage blocked,
// nothing is read or written and the next visit waits for the account.
const cacheScope = ({ userId, projectId }: ViewScope) => ({
  getScopeParts: () => [userId, projectId],
});

/** The account's value as this browser last saw it, or undefined when it never did. */
export function readCachedView(scope: ViewScope): AccountView | undefined {
  try {
    const raw = readTenantItem(cacheName(scope), cacheScope(scope));
    return raw === null ? undefined : { value: JSON.parse(raw) as unknown };
  } catch {
    return undefined;
  }
}

function cacheView(scope: ViewScope, { value }: AccountView): void {
  if (value === undefined) removeTenantItem(cacheName(scope), cacheScope(scope));
  else writeTenantItem(cacheName(scope), JSON.stringify(value), cacheScope(scope));
}

/** Changes the account does not hold: on their way, or refused. Gone on reload. */
const unsaved = new Map<string, AccountView>();
const saving = new Map<string, Promise<void>>();
/**
 * Changes made on a guess, because the account could not be read. They are put
 * on top of what the account holds before anything is sent, or saving one
 * choice would overwrite all the others with the defaults.
 */
const guessed = new Map<string, ((stored: unknown) => unknown)[]>();
/** Counts changes, so a load can tell that one overtook it. */
const changes = new Map<string, number>();

/**
 * The account's value. A change made here that is still being saved, or could
 * not be, wins over it, so a load never takes a change off the screen.
 */
export async function loadView(scope: ViewScope): Promise<AccountView> {
  const key = scopeKey(scope);
  for (;;) {
    await saving.get(key);
    const mine = unsaved.get(key);
    if (mine) return mine;
    const before = changes.get(key);
    const value = await readAccount(scope);
    // The answer predates a change made meanwhile: look again.
    if (changes.get(key) !== before) continue;
    const loaded = { value };
    cacheView(scope, loaded);
    return loaded;
  }
}

function parse(settings: string | undefined): unknown {
  if (!settings) return undefined;
  try {
    return JSON.parse(settings) as unknown;
  } catch {
    return undefined;
  }
}

export interface ViewChange {
  /** The whole view as it now looks on screen. */
  value: unknown;
  /** The same change, made to whatever the account holds. */
  apply: (stored: unknown) => unknown;
  /** False when `value` was built without ever seeing the account's. */
  known: boolean;
  onFailed: () => void;
  /** The account held other choices too: this is the view with both. */
  onCaughtUp: (value: unknown) => void;
}

/**
 * Saves a change at once. Saves of one view go one after another, so an older
 * one can never land last; of the changes that wait, only the newest is sent.
 */
export function saveView(scope: ViewScope, change: ViewChange): void {
  const key = scopeKey(scope);
  const guesses = guessed.get(key);
  if (guesses) guesses.push(change.apply);
  else if (!change.known) guessed.set(key, [change.apply]);
  unsaved.set(key, { value: change.value });
  changes.set(key, (changes.get(key) ?? 0) + 1);
  if (saving.has(key)) return;
  saving.set(
    key,
    sendLatest(scope, key, change).finally(() => saving.delete(key))
  );
}

async function readAccount(scope: ViewScope): Promise<unknown> {
  const { settings } = await projectV2.getProjectViewSettings({
    id: scope.projectId,
    view: scope.view,
  });
  return parse(settings);
}

/** Puts the guessed changes on the account's value, which is then on screen. */
async function catchUp(
  scope: ViewScope,
  key: string,
  onCaughtUp: (value: unknown) => void
): Promise<void> {
  const held = await readAccount(scope);
  const value = (guessed.get(key) ?? []).reduce((view, apply) => apply(view), held);
  guessed.delete(key);
  unsaved.set(key, { value });
  onCaughtUp(value);
}

async function sendLatest(
  scope: ViewScope,
  key: string,
  { onFailed, onCaughtUp }: ViewChange
): Promise<void> {
  for (let next = unsaved.get(key); next;) {
    let sent = next;
    let saved = true;
    try {
      if (guessed.has(key)) await catchUp(scope, key, onCaughtUp);
      sent = unsaved.get(key) ?? sent;
      await projectV2.saveProjectViewSettings({
        id: scope.projectId,
        view: scope.view,
        settings: JSON.stringify(sent.value),
      });
    } catch {
      saved = false;
    }
    if (saved) cacheView(scope, sent);
    const latest = unsaved.get(key);
    if (latest === sent) {
      if (saved) unsaved.delete(key);
      else onFailed();
      return;
    }
    next = latest;
  }
}
