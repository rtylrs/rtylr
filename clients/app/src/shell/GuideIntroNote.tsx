import { useId, useSyncExternalStore, type JSX } from 'react';
import Shepherd from 'shepherd.js';
import { useTranslation } from 'react-i18next';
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

const isTourActive = () => Boolean(Shepherd.activeTour);

/** Tells each person, once, what the guide markers are. Waits for the first-login tour. */
export function GuideIntroNote(): JSX.Element {
  const { t } = useTranslation();
  const { user } = useUserStore();
  const preferences = useGuidePreferences(user?.id);
  const { mutate } = useSaveGuidePreferences(user?.id);
  const tourActive = useSyncExternalStore(subscribeToTour, isTourActive);
  const titleId = useId();
  const shown = !tourActive && preferences?.enabled === true && !preferences.introSeen;
  const markSeen = () => mutate({ introSeen: true });

  return (
    <>
      {/* Mounted before the note, so screen readers announce it when it appears. */}
      <p className="sr-only" aria-live="polite">
        {shown ? t('guide.intro.title') : ''}
      </p>
      {shown && (
        <section
          aria-labelledby={titleId}
          // Below the menu and dialogs, and high enough to clear bottom action bars.
          className="fixed bottom-[calc(88px+env(safe-area-inset-bottom))] end-[max(1rem,env(safe-area-inset-left),env(safe-area-inset-right))] z-40 w-[calc(100%-2rem)] max-w-[22rem] rounded-xl border border-[var(--dash-border)] bg-[var(--dash-surface)] p-4 font-sans text-[var(--dash-text)] shadow-[var(--dash-shadow)]"
        >
          <p id={titleId} className="text-sm font-semibold">
            {t('guide.intro.title')}
          </p>
          <p className="mt-1 text-sm leading-relaxed text-[var(--dash-text-dim)]">
            {t('guide.intro.body')}
          </p>
          <div className="mt-3 flex flex-wrap justify-end gap-2">
            <Button
              variant="ghost"
              className="min-h-[44px] min-w-[44px]"
              onClick={() => {
                useSettingsModalStore.getState().open('/settings/account');
                markSeen();
              }}
            >
              {t('guide.intro.openSettings')}
            </Button>
            <Button className="min-h-[44px] min-w-[44px]" onClick={markSeen}>
              {t('guide.intro.dismiss')}
            </Button>
          </div>
        </section>
      )}
    </>
  );
}
