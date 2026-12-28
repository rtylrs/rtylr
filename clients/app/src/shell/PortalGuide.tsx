import { createContext, useContext, useMemo, useState, type JSX, type ReactNode } from 'react';
import { useRouterState } from '@tanstack/react-router';
import { FLAG_KEYS, useFeatureFlag } from '@voxire/config';
import { GuideProvider, GuideRegion, useGuide, type GuideContextValue } from '@voxire/guide';
import { useTranslation } from 'react-i18next';
import { isSettingsPath } from '../features/settings/settingsModalStore';
import { useUserStore } from '../shared/stores/userStore';
import { useGuidePreferences, useSaveGuidePreferences } from './guidePreferences';

interface GuideReveal {
  revealAll: boolean;
  toggle(): void;
}

const GuideRevealContext = createContext<GuideReveal | null>(null);

/** The choice of the nearest region. Null outside the portal shell. */
export function useGuideReveal(): GuideReveal | null {
  return useContext(GuideRevealContext);
}

interface GuideRevealRegionProps {
  /** Identifies what the region shows. A new value ends the choice made on the last one. */
  page: string;
  children: ReactNode;
}

/** A region whose Help button shows the dismissed markers inside it and nowhere else. */
export function GuideRevealRegion({ page, children }: GuideRevealRegionProps): JSX.Element {
  const guide = useGuide();

  // Adjusted while rendering, so a new page never shows the last page's choice.
  const [shown, setShown] = useState({ page, revealAll: false });
  if (shown.page !== page) setShown({ page, revealAll: false });
  const { revealAll } = shown;

  const value = useMemo(() => guide && { ...guide, revealAll }, [guide, revealAll]);
  const reveal = useMemo<GuideReveal>(
    () => ({
      revealAll,
      toggle: () => setShown((current) => ({ ...current, revealAll: !current.revealAll })),
    }),
    [revealAll]
  );

  if (!value) return <>{children}</>;
  return (
    <GuideRevealContext.Provider value={reveal}>
      <GuideProvider value={value}>
        <GuideRegion>{children}</GuideRegion>
      </GuideProvider>
    </GuideRevealContext.Provider>
  );
}

/** Gives every marker the signed-in person's choices, and the page its own region. */
export function PortalGuide({ children }: { children: ReactNode }): JSX.Element {
  const { i18n } = useTranslation();
  const { user } = useUserStore();
  const pathname = useRouterState({ select: (state) => state.location.pathname });
  const preferences = useGuidePreferences(user?.id);
  const { mutate } = useSaveGuidePreferences(user?.id);

  // Settings open over the page; their links only pass through a settings path.
  const [page, setPage] = useState(pathname);
  if (page !== pathname && !isSettingsPath(pathname)) setPage(pathname);

  const showUnreleased = useFeatureFlag(FLAG_KEYS.APP_GUIDE_ALL_AREAS);
  const enabled = preferences?.enabled ?? false;
  const dismissedIds = preferences?.dismissed;
  const dismissed = useMemo(() => new Set(dismissedIds), [dismissedIds]);
  const language = i18n.language;
  const value = useMemo<GuideContextValue>(
    () => ({
      enabled,
      showUnreleased,
      dismissed,
      revealAll: false,
      language,
      dismiss: (id) => mutate({ dismiss: [id] }),
      restore: (id) => mutate({ restore: [id] }),
    }),
    [enabled, showUnreleased, dismissed, language, mutate]
  );

  return (
    <GuideProvider value={value}>
      <GuideRevealRegion page={page}>{children}</GuideRevealRegion>
    </GuideProvider>
  );
}
