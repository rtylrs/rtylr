import { create } from 'zustand';

interface QueueWarnings {
  /** For each stored queue, the ids of the entries whose latest version the browser did not store. */
  notStored: Record<string, string[]>;
  /** This tab has waited long for another one to finish sending. */
  waitsForTab: boolean;
  /** The cashier has agreed to lose what is not stored. */
  mayLose: boolean;
}

/** What the cashier has to know about the queues of this tab. Never stored. */
export const useQueueWarningStore = create<QueueWarnings>()(() => ({
  notStored: {},
  waitsForTab: false,
  mayLose: false,
}));

export const countNotStored = ({ notStored }: QueueWarnings): number => Object.values(notStored).flat().length;

/** Whether the latest version of this entry is only in this tab. */
export const useIsNotStored = (id: string): boolean =>
  useQueueWarningStore(({ notStored }) => Object.values(notStored).some((ids) => ids.includes(id)));

export function reportNotStored(name: string, ids: string[]): void {
  const { notStored } = useQueueWarningStore.getState();
  if ((notStored[name] ?? []).join() === ids.join()) return;
  useQueueWarningStore.setState({ notStored: { ...notStored, [name]: ids } });
}

export function reportWaitsForTab(waitsForTab: boolean): void {
  if (useQueueWarningStore.getState().waitsForTab !== waitsForTab) useQueueWarningStore.setState({ waitsForTab });
}
