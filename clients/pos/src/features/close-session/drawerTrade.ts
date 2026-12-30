import { useCashDrawerStore } from '../../shared/stores/cashDrawerStore';
import { useRegisterSessionStore } from '../../shared/stores/registerSessionStore';
import { outstandingClosesForTrade } from '../../shared/stores/sessionCloseQueueStore';
import { TranslatableError } from '../../shared/utils/translatableError';
import { withinLimit } from '../offline-queue/sendLimit';
import { submitInCloseTurn } from '../offline-queue/sendQueues';
import { ownsSendTurn } from '../offline-queue/tabTurn';
import { canUseOffline } from '../open-session/drawerAccess';
import { closeIdentity, subscribeCloseIdentity, trustedSessionId, type CloseScope } from './closeIdentity';
import { hasUnresolvedClose, NoOpenRegisterSessionError } from './closeSessionWorkflow';

export class DrawerTradeError extends TranslatableError {
  readonly statusCode = 409;
  constructor() {
    super('Could not verify drawer for posting', 'closeSession.verifyDrawer');
  }
}

/** A request to the server got no answer in time, so nobody knows whether it did its work. */
export class UnansweredRequestError extends DrawerTradeError {}

interface DrawerTrade {
  scope: CloseScope;
  /** Recheck after any asynchronous preparation, immediately before posting. */
  assertCurrent: () => void;
}

/** Fresh money shares the close turn. Do not call this from an existing drain. */
export async function withDrawerTrade<T>(
  origin: string,
  sessionId: number | null | undefined,
  verify: () => Promise<number>,
  post: (trade: DrawerTrade) => Promise<T>
): Promise<T> {
  const { activeSession } = useRegisterSessionStore.getState();
  const scope = activeSession?.scope;
  if (sessionId === null && !activeSession) throw new NoOpenRegisterSessionError();
  if (!scope || sessionId !== scope.sessionId || origin !== closeIdentity()) throw new DrawerTradeError();
  let expired = false;
  const stop = subscribeCloseIdentity();
  const assertCurrent = () => {
    const drawer = useCashDrawerStore.getState();
    try {
      if (!expired && ownsSendTurn() && origin === closeIdentity() &&
          activeSession === useRegisterSessionStore.getState().activeSession &&
          sessionId === trustedSessionId() && drawer.opened && drawer.sessionId === sessionId &&
          drawer.scope?.sessionId === sessionId && canUseOffline(drawer.scope) &&
          !hasUnresolvedClose(sessionId, outstandingClosesForTrade())) return;
    } catch {
      // Unreadable recovery data cannot establish that this drawer is clear.
    }
    throw new DrawerTradeError();
  };
  try {
    let started!: () => void;
    const entered = new Promise<void>(resolve => { started = resolve; });
    const turn = submitInCloseTurn(async () => {
      assertCurrent();
      started();
      const verified = await withinLimit(verify()).catch(error => {
        if (error instanceof TranslatableError || error instanceof NoOpenRegisterSessionError) throw error;
        throw new DrawerTradeError();
      });
      assertCurrent();
      if (verified !== sessionId) throw new DrawerTradeError();
      return post({ scope, assertCurrent });
    });
    // A late lock grant cannot start work after the caller has stopped waiting.
    await withinLimit(Promise.race([entered, turn])).catch(() => { throw new DrawerTradeError(); });
    return await turn;
  } finally {
    expired = true;
    stop();
  }
}
