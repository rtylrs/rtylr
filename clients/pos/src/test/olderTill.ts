import { vi } from 'vitest';

/** A till tab that is still on 9.8.0 to 9.8.4, with the sales queue of that version. */
export async function openOlderTab() {
  vi.resetModules();
  const { useOfflineQueueStore } = await import('./olderOfflineQueueStore');
  await useOfflineQueueStore.persist.rehydrate();
  return useOfflineQueueStore;
}
