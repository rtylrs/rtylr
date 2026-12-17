import { create } from 'zustand';

interface QueueWarnings {
  /** For each stored queue, how many of its entries the browser did not store. */
  notStored: Record<string, number>;
  /** This tab has waited long for another one to finish sending. */
  waitsForTab: boolean;
}

/** What the cashier has to know about the queues of this tab. Never stored. */
export const useQueueWarningStore = create<QueueWarnings>()(() => ({ notStored: {}, waitsForTab: false }));

export function reportNotStored(name: string, count: number): void {
  const { notStored } = useQueueWarningStore.getState();
  if ((notStored[name] ?? 0) === count) return;
  useQueueWarningStore.setState({ notStored: { ...notStored, [name]: count } });
}

export function reportWaitsForTab(waitsForTab: boolean): void {
  if (useQueueWarningStore.getState().waitsForTab !== waitsForTab) useQueueWarningStore.setState({ waitsForTab });
}
