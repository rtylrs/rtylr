import { useUserProjectPref } from '../../shared/lib/useUserProjectPref';
import {
  DEFAULT_BOARD_VIEW_SETTINGS,
  parseBoardViewSettings,
  type BoardViewSettings,
} from './boardViewSettings';

/** Only what changed: card fields that are left out stay as they are too. */
export type BoardViewPatch = Partial<Omit<BoardViewSettings, 'cardFields'>> & {
  cardFields?: Partial<BoardViewSettings['cardFields']>;
};

export interface BoardViewSettingsState {
  settings: BoardViewSettings;
  /** Change some settings; the rest stay as they are. Saved at once. */
  update: (patch: BoardViewPatch) => void;
  /** Back to the default board. */
  reset: () => void;
  /** False while a browser with no copy waits for the account's settings. */
  ready: boolean;
}

/**
 * The signed-in person's board settings for one project, kept on their
 * account. The user id is passed in rather than read here, because the board
 * already has it from its filters and tests stub that one source.
 */
export function useBoardViewSettings(
  projectId: string,
  userId: string | null
): BoardViewSettingsState {
  const [settings, change, ready] = useUserProjectPref(
    'board',
    userId,
    projectId,
    parseBoardViewSettings
  );

  return {
    settings,
    update: (patch) =>
      change((current) => ({
        ...current,
        ...patch,
        cardFields: { ...current.cardFields, ...patch.cardFields },
      })),
    reset: () => change(() => DEFAULT_BOARD_VIEW_SETTINGS),
    ready,
  };
}
