import { createContext, useContext, type JSX, type ReactNode } from 'react';
import type { GuideContextValue } from './types';

const GuideContext = createContext<GuideContextValue | null>(null);

export function GuideProvider({
  value,
  children,
}: {
  value: GuideContextValue;
  children: ReactNode;
}): JSX.Element {
  return <GuideContext.Provider value={value}>{children}</GuideContext.Provider>;
}

/** Null outside a provider, where markers render nothing. */
export function useGuide(): GuideContextValue | null {
  return useContext(GuideContext);
}
