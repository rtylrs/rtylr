import { useCallback, useEffect, useRef, useState } from 'react';
import { useRegisterSessionStore } from '../../shared/stores/registerSessionStore';
import {
  observeDraft, readDraftContext, reviewCloseDraft, saveCloseDraft, type DraftContext,
} from './closeDraft';
import { closeIdentity } from './closeIdentity';
import { CloseIdentityError, InvalidCountedCashError, type CurrencyCountInput } from './closeSessionWorkflow';
import { countKey, type PreparedClose } from './prepareClose';

type DraftReview = Awaited<ReturnType<typeof reviewCloseDraft>>;

export function useDraftCount(invalidate: () => void) {
  const [context, setContext] = useState<DraftContext | null>(null);
  const [review, setReview] = useState<DraftReview | null>(null);
  const [error, setError] = useState<string | null>(null);
  const [inputs, setInputs] = useState<Record<string, string>>({});
  const restored = useRef<string | null>(null);
  const generation = useRef(0);
  const reset = useCallback(() => {
    generation.current++;
    setReview(null);
    setError(null);
  }, []);
  const load = useCallback((count: PreparedClose['count']) => {
    reset();
    try {
      const next = readDraftContext(count);
      if (next) {
        const identity = JSON.stringify([next.draft?.revision, next.currencies]);
        if (next.draft && restored.current !== identity) {
          setInputs(next.changed ? {} :
            Object.fromEntries(next.draft.counts.map(c => [c.currency, c.input])));
        } else if (!next.draft && restored.current) {
          setInputs({});
        }
        restored.current = next.draft ? identity : null;
      }
      setContext(next);
      if (!next && count.kind !== 'blocked' && useRegisterSessionStore.getState().activeSession?.scope)
        return false;
      return true;
    } catch {
      setContext(null);
      setError('closeSession.draftReadError');
      return false;
    }
  }, [reset]);
  const scope = useRegisterSessionStore(s => s.activeSession?.scope);
  useEffect(() => {
    if (!scope) return;
    const stop = observeDraft(scope, () => {
      reset();
      invalidate();
      setError('closeSession.draftChanged');
    });
    return () => {
      generation.current++;
      stop();
    };
  }, [scope, invalidate]);

  const actOnDraft = async (lines: CurrencyCountInput[], prepared: PreparedClose) => {
    if (!context) return;
    const { scope, draft } = context;
    const origin = closeIdentity();
    const request = ++generation.current;
    const current = () => request === generation.current && origin === closeIdentity();
    setError(null);
    const save = context.offline || !draft || JSON.stringify(lines) !== JSON.stringify(draft.counts);
    try {
      if (save) {
        const saved = await saveCloseDraft(scope, lines, draft?.revision ?? null, current, context);
        if (!current()) return;
        restored.current = JSON.stringify([saved.revision, context.currencies]);
        setContext({ ...context, draft: saved, changed: false });
      } else {
        const approved = await reviewCloseDraft(scope, draft, context);
        if (!current()) return;
        if (prepared.count.kind === 'blocked' || countKey(prepared.count) !== countKey(approved.count) ||
            prepared.movement !== approved.movement || prepared.money !== '[]') throw new CloseIdentityError();
        setReview(approved);
      }
    } catch (failure) {
      if (!current()) return;
      if (!save) invalidate();
      setError(!save ? 'closeSession.draftReviewError' :
        failure instanceof InvalidCountedCashError ? 'closeSession.invalidAmount' : 'closeSession.draftSaveError');
    }
  };

  const visibleInputs = !context && restored.current ? {} : inputs;
  return { context, review, error, inputs: visibleInputs, setInputs, reset, load, actOnDraft };
}
