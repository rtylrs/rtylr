import { createContext, useContext, useMemo, useState, type JSX, type ReactNode } from 'react';
import { useRouterState } from '@tanstack/react-router';
import { GuideProvider, type GuideContextValue } from '@voxire/guide';
import { useTranslation } from 'react-i18next';
import { isSettingsPath } from '../features/settings/settingsModalStore';
import { useUserStore } from '../shared/stores/userStore';
import { useGuidePreferences, useSaveGuidePreferences } from './guidePreferences';

interface GuideReveal {
  revealAll: boolean;
  toggle(): void;
}

const GuideRevealContext = createContext<GuideReveal | null>(null);

/** Null outside the portal shell. */
export function useGuideReveal(): GuideReveal | null {
  return useContext(GuideRevealContext);
}

/** Gives every marker the signed-in person's choices. */
export function PortalGuide({ children }: { children: ReactNode }): JSX.Element {
  const { i18n } = useTranslation();
  const { user } = useUserStore();
  const pathname = useRouterState({ select: (state) => state.location.pathname });
  const preferences = useGuidePreferences(user?.id);
  const { mutate } = useSaveGuidePreferences(user?.id);

  // Adjusted while rendering, so a new page never shows the last page's choice.
  const [shown, setShown] = useState({ pathname, revealAll: false });
  // Settings open over the page; their links only pass through a settings path.
  if (shown.pathname !== pathname && !isSettingsPath(pathname)) {
    setShown({ pathname, revealAll: false });
  }
  const { revealAll } = shown;

  const enabled = preferences?.enabled ?? false;
  const dismissedIds = preferences?.dismissed;
  const dismissed = useMemo(() => new Set(dismissedIds), [dismissedIds]);
  const language = i18n.language;
  const value = useMemo<GuideContextValue>(
    () => ({
      enabled,
      dismissed,
      revealAll,
      language,
      dismiss: (id) => mutate({ dismiss: [id] }),
      restore: (id) => mutate({ restore: [id] }),
    }),
    [enabled, dismissed, revealAll, language, mutate]
  );
  const reveal = useMemo<GuideReveal>(
    () => ({
      revealAll,
      toggle: () => setShown((current) => ({ ...current, revealAll: !current.revealAll })),
    }),
    [revealAll]
  );

  return (
    <GuideRevealContext.Provider value={reveal}>
      <GuideProvider value={value}>{children}</GuideProvider>
    </GuideRevealContext.Provider>
  );
}
