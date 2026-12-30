import { create } from 'zustand';

/**
 * True while an order discount is on its way and the new total is not read yet.
 * Until then the total on the screen is the old one, so nothing may be charged
 * and no further discount given.
 */
export const useOrderDiscountStore = create<{ sending: boolean }>()(() => ({ sending: false }));
