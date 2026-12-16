import { describe, expect, it } from 'vitest';
import {
  MAX_LABEL_LENGTH,
  MAX_REASONS,
  addBuiltIn,
  addOwn,
  addProblem,
  fromList,
  move,
  removeAt,
  removedBuiltIns,
  sameReasons,
  toSave,
  type EditableReason,
} from './reasonList';

const latte: EditableReason[] = [
  { kind: 'builtIn', code: 'customer_left' },
  { kind: 'own', label: 'Spilled drink' },
];

describe('reason list editing', () => {
  it('reads a saved list and saves it back in the same shape', () => {
    const items = fromList({
      reasons: [{ code: 'customer_left' }, { label: 'Spilled drink' }, {}],
    });
    expect(items).toEqual(latte);
    expect(toSave(items)).toEqual([{ code: 'customer_left' }, { label: 'Spilled drink' }]);
  });

  it('refuses a label the server would refuse', () => {
    expect(addProblem(latte, '   ')).toBe('empty');
    expect(addProblem(latte, 'é'.repeat(MAX_LABEL_LENGTH + 1))).toBe('tooLong');
    expect(addProblem(latte, 'é'.repeat(MAX_LABEL_LENGTH))).toBeNull();
    expect(addProblem(latte, ' OTHER ')).toBe('reserved');
    expect(addProblem(latte, 'spilled DRINK')).toBe('duplicate');
    const full = Array.from({ length: MAX_REASONS }, (_, i): EditableReason => ({
      kind: 'own',
      label: `r${i}`,
    }));
    expect(addProblem(full, 'one more')).toBe('full');
    expect(addProblem(latte, 'Wrong table')).toBeNull();
  });

  it('adds trimmed labels and each built-in reason once', () => {
    expect(addOwn(latte, '  Wrong table ').at(-1)).toEqual({ kind: 'own', label: 'Wrong table' });
    expect(addBuiltIn(latte, 'customer_left')).toBe(latte);
    expect(addBuiltIn(latte, 'kitchen_problem').at(-1)).toEqual({
      kind: 'builtIn',
      code: 'kitchen_problem',
    });
  });

  it('moves within the list and removes by place', () => {
    expect(move(latte, 0, 1)).toEqual([latte[1], latte[0]]);
    expect(move(latte, 0, -1)).toBe(latte);
    expect(move(latte, 1, 1)).toBe(latte);
    expect(removeAt(latte, 0)).toEqual([latte[1]]);
  });

  it('offers back only the built-in reasons that were removed, in their order', () => {
    expect(
      removedBuiltIns(latte, ['entered_by_mistake', 'customer_changed_mind', 'customer_left'])
    ).toEqual(['entered_by_mistake', 'customer_changed_mind']);
  });

  it('tells a changed list from an unchanged one, ignoring the case of labels', () => {
    expect(sameReasons(latte, [...latte])).toBe(true);
    expect(sameReasons(latte, [latte[0], { kind: 'own', label: 'spilled drink' }])).toBe(true);
    expect(sameReasons(latte, [latte[1], latte[0]])).toBe(false);
    expect(sameReasons(latte, [latte[0]])).toBe(false);
  });
});
