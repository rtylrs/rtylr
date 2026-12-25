import { useId, useSyncExternalStore, type JSX } from 'react';
import Shepherd from 'shepherd.js';
import { useTranslation } from 'react-i18next';
import { isTourDue } from '../shared/hooks/useOnboardingTour';
import { useSettingsModalStore } from '../features/settings/settingsModalStore';
import { Button } from '../shared/components/ui';
import { useUserStore } from '../shared/stores/userStore';
import { useGuidePreferences, useSaveGuidePreferences } from './guidePreferences';

// 'show' rather than 'start' or 'active': those fire before activeTour is set.
function subscribeToTour(onChange: () => void) {
  Shepherd.on('show', onChange);
  Shepherd.on('inactive', onChange);
  return () => {
    Shepherd.off('show', onChange);
    Shepherd.off('inactive', onChange);
  };
}

interface GuideIntroNoteProps {
  /** This page starts the first-login tour for anyone who has not had it. */
  tourExpected: boolean;
}

/**
 * Tells each person, once, what the guide markers are. Stays out of the way of the
 * first-login tour: while one is open, and on its page until a due one has run.
 */
export function GuideIntroNote({ tourExpected }: GuideIntroNoteProps): JSX.Element {
  const { t } = useTranslation();
  const { user } = useUserStore();
  const preferences = useGuidePreferences(user?.id);
  const { mutate } = useSaveGuidePreferences(user?.id);
  // Read as one value, so the tour ending re-checks whether it is still due.
  const tourAhead = useSyncExternalStore(
    subscribeToTour,
    () => Boolean(Shepherd.activeTour) || (tourExpected && isTourDue(user))
  );
  const titleId = useId();
  const shown = !tourAhead && preferences?.enabled === true && !preferences.introSeen;
  const markSeen = () => mutate({ introSeen: true });
  // Both buttons leave with the note, which would drop keyboard focus to the page body.
  const focusMain = () => document.getElementById('main-content')?.focus({ preventScroll: true });

  return (
    <>
      {/* Mounted before the note, so screen readers announce it when it appears. */}
      <p className="sr-only" aria-live="polite">
        {shown ? t('guide.intro.title') : ''}
      </p>
      {shown && (
        <section
          aria-labelledby={titleId}
          // Placed to clear bottom action bars. On phones Caret covers the page at 45; the
          // menu starts at 47 and dialogs are at 50, so the note sits between them.
          className="fixed bottom-[calc(88px+env(safe-area-inset-bottom))] end-[max(1rem,env(safe-area-inset-left),env(safe-area-inset-right))] z-[46] w-[calc(100%-2rem)] max-w-[22rem] rounded-xl border border-[var(--dash-border)] bg-[var(--dash-surface)] p-3 font-sans text-[var(--dash-text)] shadow-[var(--dash-shadow)] sm:p-4"
        >
          <p id={titleId} className="text-sm font-semibold">
            {t('guide.intro.title')}
          </p>
          {/* One line on phones, where the full text would cover a quarter of the page. */}
          <p className="mt-1 text-sm text-[var(--dash-text-dim)] sm:hidden">
            {t('guide.intro.bodyShort')}
          </p>
          <p className="mt-1 hidden text-sm leading-relaxed text-[var(--dash-text-dim)] sm:block">
            {t('guide.intro.body')}
          </p>
          <div className="mt-1 flex flex-wrap justify-end gap-2 sm:mt-3">
            <Button
              variant="ghost"
              className="min-h-[44px] min-w-[44px]"
              onClick={() => {
                // First, because the settings dialog takes focus as it opens.
                focusMain();
                useSettingsModalStore.getState().open('/settings/account');
                markSeen();
              }}
            >
              {t('guide.intro.openSettings')}
            </Button>
            <Button
              className="min-h-[44px] min-w-[44px]"
              onClick={() => {
                focusMain();
                markSeen();
              }}
            >
              {t('guide.intro.dismiss')}
            </Button>
          </div>
        </section>
      )}
    </>
  );
}
