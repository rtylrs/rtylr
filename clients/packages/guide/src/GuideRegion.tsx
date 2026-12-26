import {
  createContext,
  useContext,
  useLayoutEffect,
  useState,
  useSyncExternalStore,
  type JSX,
  type ReactNode,
} from 'react';

/** Lives outside React state, so a marker mounting renders only the readers. */
interface MarkerCount {
  hasMarkers(): boolean;
  /** Counts one marker until the returned function runs. */
  add(): () => void;
  subscribe(onChange: () => void): () => void;
}

function createMarkerCount(): MarkerCount {
  let count = 0;
  const listeners = new Set<() => void>();
  const change = (by: number) => {
    count += by;
    listeners.forEach((listener) => listener());
  };

  return {
    hasMarkers: () => count > 0,
    add: () => {
      change(1);
      return () => change(-1);
    },
    subscribe: (onChange) => {
      listeners.add(onChange);
      return () => listeners.delete(onChange);
    },
  };
}

const GuideRegionContext = createContext<MarkerCount | null>(null);

/** A part of the screen with its own markers, such as a page or a window over it. */
export function GuideRegion({ children }: { children: ReactNode }): JSX.Element {
  const [markers] = useState(createMarkerCount);
  return <GuideRegionContext.Provider value={markers}>{children}</GuideRegionContext.Provider>;
}

const noSubscription = () => () => {};
const noMarkers = () => false;

/** True while at least one marker is mounted in the nearest region, dismissed ones included. */
export function useRegionHasMarkers(): boolean {
  const markers = useContext(GuideRegionContext);
  return useSyncExternalStore(
    markers?.subscribe ?? noSubscription,
    markers?.hasMarkers ?? noMarkers,
    noMarkers
  );
}

/** Counts the calling marker in its nearest region while `active`. */
export function useCountedInRegion(active: boolean): void {
  const markers = useContext(GuideRegionContext);
  // Before paint, so a section and its Help button appear in the same frame.
  useLayoutEffect(() => (active ? markers?.add() : undefined), [active, markers]);
}
