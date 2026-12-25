import { describe, expect, it } from 'vitest';
import {
  DEFAULT_BOARD_VIEW_SETTINGS,
  DEFAULT_CARD_FIELDS,
  parseBoardViewSettings,
} from './boardViewSettings';

describe('board view defaults', () => {
  it('reproduce the board as it was: no grouping, 14 days, fixed columns', () => {
    expect(DEFAULT_BOARD_VIEW_SETTINGS.groupBy).toBe('none');
    expect(DEFAULT_BOARD_VIEW_SETTINGS.hideDoneAfterDays).toBe(14);
    expect(DEFAULT_BOARD_VIEW_SETTINGS.columnWidth).toBe('fixed');
  });

  it('show the fields the card always showed and none it did not', () => {
    expect(DEFAULT_CARD_FIELDS).toEqual({
      key: true,
      priority: true,
      labels: true,
      assignee: true,
      subtasks: true,
      dueDate: true,
      estimate: false,
      cycle: false,
      milestone: false,
      // New with task relations, on so a blocked card says so out of the box.
      blocked: true,
    });
  });

  it('turns the blocked badge on for boards saved before it existed', () => {
    const parsed = parseBoardViewSettings({ cardFields: { estimate: true } });
    expect(parsed.cardFields.blocked).toBe(true);
  });
});

describe('parseBoardViewSettings', () => {
  it('keeps each valid field and defaults each invalid one', () => {
    const parsed = parseBoardViewSettings({
      groupBy: 'sprint',
      hideDoneAfterDays: 3,
      columnWidth: 'flexible',
      cardFields: { estimate: true, key: 'yes' },
    });
    expect(parsed.groupBy).toBe('none');
    expect(parsed.hideDoneAfterDays).toBe(14);
    expect(parsed.columnWidth).toBe('flexible');
    expect(parsed.cardFields).toEqual({ ...DEFAULT_CARD_FIELDS, estimate: true });
  });

  it('gives the defaults for nothing stored or anything that is not settings', () => {
    for (const raw of [undefined, null, 'priority', 7]) {
      expect(parseBoardViewSettings(raw)).toEqual(DEFAULT_BOARD_VIEW_SETTINGS);
    }
  });

  it('keeps never as a hide choice', () => {
    expect(parseBoardViewSettings({ hideDoneAfterDays: null }).hideDoneAfterDays).toBeNull();
  });

  it('keeps a custom field grouping and drops a malformed one', () => {
    expect(parseBoardViewSettings({ groupBy: 'field:12' }).groupBy).toBe('field:12');
    expect(parseBoardViewSettings({ groupBy: 'field:abc' }).groupBy).toBe('none');
  });
});
