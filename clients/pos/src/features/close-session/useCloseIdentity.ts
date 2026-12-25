import { useSyncExternalStore } from 'react';
import { closeIdentity, subscribeCloseIdentity } from './closeIdentity';

/** Mount for the entire count so even changes between requests invalidate confirmation. */
export function useCloseIdentity(): string {
  return useSyncExternalStore(subscribeCloseIdentity, closeIdentity);
}
