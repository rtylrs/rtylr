import { describe, expect, it } from 'vitest';
import {
  createDefaultSidebarPreferences,
  type SidebarPreferences,
} from '../../../shared/lib/sidebarPreferences';
import { moveItemInPreferences } from './SidebarSettingsSection';

const withLocked = (id: string): SidebarPreferences => {
  const preferences = createDefaultSidebarPreferences();
  return {
    ...preferences,
    items: preferences.items.map((item) =>
      item.id === id ? { ...item, lockedGroup: true } : item
    ),
  };
};
const plan = (preferences: SidebarPreferences): string[] =>
  preferences.groups.find((group) => group.id === 'plan')?.itemIds ?? [];

describe('moveItemInPreferences', () => {
  it('swaps a top level item with the next one and leaves the groups alone', () => {
    const before = createDefaultSidebarPreferences();
    const after = moveItemInPreferences(before, 'builtin:inbox', 1);
    expect(after.topLevelItemIds.slice(0, 3)).toEqual([
      'builtin:my-issues',
      'builtin:inbox',
      'builtin:team-tasks',
    ]);
    expect(after.groups).toEqual(before.groups);
    expect(before.topLevelItemIds[0]).toBe('builtin:inbox');
  });

  it('swaps inside the group that holds the item', () => {
    const before = createDefaultSidebarPreferences();
    const after = moveItemInPreferences(before, 'builtin:cycles', -1);
    expect(plan(after).slice(0, 2)).toEqual(['builtin:cycles', 'builtin:roadmap']);
    expect(after.topLevelItemIds).toEqual(before.topLevelItemIds);
  });

  it('changes nothing at the ends, for a locked item or for an unknown one', () => {
    const before = createDefaultSidebarPreferences();
    expect(moveItemInPreferences(before, 'builtin:inbox', -1)).toEqual(before);
    expect(moveItemInPreferences(before, 'builtin:triage', 1)).toEqual(before);
    expect(moveItemInPreferences(before, 'project:404', 1)).toEqual(before);
    const locked = withLocked('builtin:cycles');
    expect(moveItemInPreferences(locked, 'builtin:cycles', -1)).toEqual(locked);
  });
});
