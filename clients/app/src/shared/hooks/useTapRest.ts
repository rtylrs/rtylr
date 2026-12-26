import { useState } from 'react';

/** Long enough to outlast a double tap, short enough not to hold up a tap that is meant. */
const TAP_REST_MS = 500;

interface TapRest {
  /** Call this when buttons appear or change under the finger. */
  start: () => void;
  /** Whether a press now is likely the second half of a double tap. */
  isResting: () => boolean;
}

const createTapRest = (): TapRest => {
  let since = Number.NEGATIVE_INFINITY;
  return {
    start: () => {
      since = performance.now();
    },
    isResting: () => performance.now() - since < TAP_REST_MS,
  };
};

/**
 * Keeps the second half of a double tap off whatever has just been drawn there.
 * Buttons are not disabled meanwhile, which would make them flash.
 */
export function useTapRest(): TapRest {
  const [rest] = useState(createTapRest);
  return rest;
}
