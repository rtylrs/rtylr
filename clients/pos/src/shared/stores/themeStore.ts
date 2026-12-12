import { create } from 'zustand';
import { persist } from 'zustand/middleware';

export type POSTheme = 'dark' | 'light' | 'midnight' | 'slate' | 'aurora';

/** Theme ids in picker order. Their names live in the locale files under `settings.themes`. */
export const POS_THEME_OPTIONS: Array<{ value: POSTheme }> = [
  { value: 'dark' },
  { value: 'light' },
  { value: 'midnight' },
  { value: 'slate' },
  { value: 'aurora' },
];

interface ThemeState {
  theme: POSTheme;
}

interface ThemeActions {
  toggleTheme: () => void;
  setTheme: (theme: string) => void;
}

export function normalizePOSTheme(theme: unknown): POSTheme {
  return POS_THEME_OPTIONS.some((option) => option.value === theme) ? (theme as POSTheme) : 'dark';
}

function mergeTheme(
  persistedState: unknown,
  currentState: ThemeState & ThemeActions
): ThemeState & ThemeActions {
  const persisted = (persistedState ?? {}) as Partial<ThemeState>;
  return {
    ...currentState,
    ...persisted,
    theme: normalizePOSTheme(persisted.theme ?? currentState.theme),
  };
}

const initialState: ThemeState = {
  theme: 'dark',
};

export const useThemeStore = create<ThemeState & ThemeActions>()(
  persist(
    (set, get) => ({
      ...initialState,

      toggleTheme: () => {
        const currentTheme = get().theme;
        set({ theme: currentTheme === 'light' ? 'dark' : 'light' });
      },

      setTheme: (theme) => set({ theme: normalizePOSTheme(theme) }),
    }),
    {
      name: 'theme-store',
      merge: mergeTheme,
    }
  )
);
