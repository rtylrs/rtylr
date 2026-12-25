import type { ReactNode } from 'react';

/**
 * Lays figure cards out two to a row on phones and four on wide screens, where
 * a short row keeps its cards a quarter wide. A card never gets narrower than
 * its figure: one that needs more room takes it from its neighbours, or a row
 * of its own.
 */
export const FigureGrid = ({ children }: { children: ReactNode }) => (
  <div className="flex flex-wrap gap-4 *:min-w-min *:grow *:basis-2/5 lg:*:max-w-[calc(25%-12px)] lg:*:basis-1/5">
    {children}
  </div>
);

/** The headline number of a card. Never cut short: "$3,14…" reads as another amount. */
export const Figure = ({ children }: { children: ReactNode }) => (
  <p
    className="text-xl sm:text-2xl font-bold whitespace-nowrap"
    style={{ color: 'var(--hub-text)' }}
  >
    {children}
  </p>
);
