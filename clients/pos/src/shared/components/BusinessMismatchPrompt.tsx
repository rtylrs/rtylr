import React, { useEffect, useState } from 'react';
import { hasBusinessMismatch, onBusinessMismatch, readTokenUserId } from '@voxire/api';
import { useTranslation } from 'react-i18next';
import { isSending, whenSent } from '../../features/offline-queue/sendQueues';
import { countNotStored, useQueueWarningStore } from '../stores/queueWarningStore';
import { getCookie } from '../services/api/cookies';

interface BusinessMismatchPromptProps {
  onReload?: () => void;
}

type Changed = 'business' | 'person';

function reloadTill(): void {
  useQueueWarningStore.setState({ mayLose: true });
  window.location.reload();
}

const signedInPerson = (): string | null => readTokenUserId(getCookie('token'));

/**
 * Asks for a reload once this tab no longer belongs to the sign-in of the
 * browser: the business changed, or another person signed in. Nothing reloads
 * by itself, because a sale may be on the screen, and it asks a second time
 * while something is not stored, because the reload loses that.
 */
export function BusinessMismatchPrompt({
  onReload = reloadTill,
}: BusinessMismatchPromptProps): React.JSX.Element | null {
  const { t } = useTranslation();
  const [changed, setChanged] = useState<Changed | null>(() => (hasBusinessMismatch() ? 'business' : null));
  const [finishing, setFinishing] = useState(false);
  const [askedAgain, setAskedAgain] = useState(false);
  const losesEntries = useQueueWarningStore((s) => countNotStored(s) > 0);

  useEffect(() => {
    let person = signedInPerson();
    const isAnotherPerson = (): boolean => {
      const now = signedInPerson();
      person ??= now;
      return now !== null && now !== person;
    };
    const look = (): void => {
      if (document.visibilityState === 'visible' && isAnotherPerson()) setChanged((shown) => shown ?? 'person');
    };
    const stop = onBusinessMismatch(({ expectedBusinessId, actualBusinessId }) =>
      setChanged(expectedBusinessId === actualBusinessId && isAnotherPerson() ? 'person' : 'business')
    );
    document.addEventListener('visibilitychange', look);
    window.addEventListener('focus', look);
    return () => {
      stop();
      document.removeEventListener('visibilitychange', look);
      window.removeEventListener('focus', look);
    };
  }, []);

  if (!changed) return null;

  const reload = async (): Promise<void> => {
    if (isSending()) {
      setFinishing(true);
      await whenSent();
      setFinishing(false);
    }
    if (countNotStored(useQueueWarningStore.getState()) > 0 && !askedAgain) setAskedAgain(true);
    else onReload();
  };

  const buttonText = (): string => {
    if (finishing) return t('shared.businessMismatch.sending');
    return t(losesEntries && askedAgain ? 'shared.businessMismatch.reloadAndLose' : 'shared.businessMismatch.reload');
  };

  return (
    <div
      role="alertdialog"
      aria-modal="true"
      aria-labelledby="pos-business-mismatch-title"
      aria-describedby="pos-business-mismatch-description"
      className={`fixed inset-0 z-[99999] flex items-center justify-center p-6 ${
        changed === 'person' ? 'bg-pos-bg' : 'bg-black/70'
      }`}
    >
      <div className="w-full max-w-md rounded-xl border border-pos-border bg-pos-card p-6 text-pos-text shadow-2xl">
        <h2 id="pos-business-mismatch-title" className="mb-3 text-lg font-semibold">
          {t(changed === 'person' ? 'shared.businessMismatch.personTitle' : 'shared.businessMismatch.title')}
        </h2>
        <div id="pos-business-mismatch-description" className="mb-5 space-y-3 text-[15px] leading-normal">
          <p>{t(changed === 'person' ? 'shared.businessMismatch.personMessage' : 'shared.businessMismatch.message')}</p>
          {losesEntries ? (
            <p className="font-semibold">{t('shared.businessMismatch.notStored')}</p>
          ) : (
            changed === 'person' && <p>{t('shared.businessMismatch.stored')}</p>
          )}
        </div>
        <button
          type="button"
          autoFocus
          disabled={finishing}
          onClick={({ detail }) => {
            // A double tap must not answer the second question too.
            if (detail < 2) void reload();
          }}
          className="h-12 w-full rounded-lg bg-pos-text font-bold text-pos-bg disabled:opacity-50"
        >
          {buttonText()}
        </button>
      </div>
    </div>
  );
}
