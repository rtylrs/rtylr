/** The notifications page's filter tabs. */
export type View = 'all' | 'mentioned' | 'assigned' | 'done';

export const VIEWS: View[] = ['all', 'mentioned', 'assigned', 'done'];

/** Keyboard shortcuts, as the help dialog lists them. */
export const SHORTCUTS: { keys: string[]; label: string }[] = [
  { keys: ['j', 'k'], label: 'move' },
  { keys: ['Enter'], label: 'open' },
  { keys: ['e'], label: 'done' },
  { keys: ['u'], label: 'unread' },
  { keys: ['s'], label: 'snooze' },
  { keys: ['r'], label: 'reply' },
  { keys: ['x'], label: 'select' },
  { keys: ['Esc'], label: 'clear' },
  { keys: ['?'], label: 'help' },
];
