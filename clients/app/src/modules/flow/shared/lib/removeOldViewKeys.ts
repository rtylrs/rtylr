const OLD_KEYS = /^flow:(board:view|board:groupBy|list:columns|list:groupBy):/;

/**
 * Forgets the board and list views this browser kept for itself before the
 * account did. They are not carried over: everyone starts from the defaults.
 */
export function removeOldViewKeys(): void {
  try {
    Array.from({ length: localStorage.length }, (_, i) => localStorage.key(i) ?? '')
      .filter((key) => OLD_KEYS.test(key))
      .forEach((key) => localStorage.removeItem(key));
  } catch {
    // Storage blocked: there is nothing to forget.
  }
}
