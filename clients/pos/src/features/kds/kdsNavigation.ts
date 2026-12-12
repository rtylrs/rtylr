/**
 * How far a bump-bar navigation key moves the ticket selection: forward,
 * back, or not at all for any other key.
 *
 * Tickets flow in reading direction, so in a right-to-left layout the next
 * ticket sits to the left: the left arrow moves forward there. Up and down
 * never mirror.
 */
export function navigationStep(key: string, dir: 'ltr' | 'rtl' = 'ltr'): -1 | 0 | 1 {
  const forward = dir === 'rtl' ? 'ArrowLeft' : 'ArrowRight';
  const back = dir === 'rtl' ? 'ArrowRight' : 'ArrowLeft';
  if (key === forward || key === 'ArrowDown') return 1;
  if (key === back || key === 'ArrowUp') return -1;
  return 0;
}
