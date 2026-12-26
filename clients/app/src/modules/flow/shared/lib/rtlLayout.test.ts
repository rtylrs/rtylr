import { readFileSync } from 'node:fs';
import { join } from 'node:path';

const sourceRoot = join(import.meta.dirname, '../..');

function source(path: string): string {
  return readFileSync(join(sourceRoot, path), 'utf8');
}

/**
 * Flow renders inside the shared `dir` attribute that `@voxire/i18n` sets on
 * `<html>`, so its own geometry has to be direction-agnostic. These assertions
 * mirror `apps/erp/src/shared/lib/rtlLayout.test.ts`: they pin the logical
 * utilities in place and fail if a physical `left-*`/`right-*`/`text-left`
 * class is reintroduced.
 */
describe('Flow RTL layout', () => {
  it('anchors popovers that hang off a trigger to the inline start edge', () => {
    const comment = source('shared/components/CommentInput.tsx');
    const projectSelect = source('shared/components/ProjectSelect.tsx');

    expect(comment).toContain('absolute start-2 bottom-full');
    expect(projectSelect).toContain('absolute top-full start-0');

    for (const file of [comment, projectSelect]) {
      expect(file).not.toContain('left-0');
      expect(file).not.toContain('left-2');
      expect(file).not.toContain('text-left');
    }
  });

  it('anchors the board column menu to the inline end edge', () => {
    const board = source('features/projects/ProjectBoard.tsx');

    expect(board).toContain('absolute end-0 top-full');

    expect(board).not.toContain('right-0');
    expect(board).not.toContain('text-left');

    // Was `expect(board).toContain('me-1')`, which pinned one utility on one
    // element. That element is gone: the empty-column button it sat in became a
    // sentence, and the add control beside it spaces with `gap`, which has no
    // direction to get wrong. Asserting the presence of a specific logical
    // utility fails when the code stops needing it, which is the wrong way
    // round.
    //
    // The property is that no *physical* inline spacing appears at all, which is
    // stronger than the old pair and cannot be satisfied by accident.
    for (const physical of ['mr-', 'ml-', 'pr-', 'pl-']) {
      expect(board, `physical spacing utility ${physical}`).not.toContain(physical);
    }
  });

  it('keeps the task detail meta rail logical', () => {
    const detail = source('features/tasks/TaskDetail.tsx');
    // The comment count badge and the activity timestamps moved here with the
    // activity tabs (T-603).
    const activity = source('features/tasks/components/TaskActivityTabs.tsx');

    // The rail is only drawn from 1024px, so its border needs no breakpoint.
    expect(detail).toContain('overflow-y-auto border-s ');
    // The label popover is the shared LabelPicker now (T-338): a portalled
    // Radix popover that aligns to the reading direction itself.
    expect(activity).toContain('ms-1.5');
    expect(activity).toContain('ms-2');

    for (const file of [detail, activity]) {
      expect(file).not.toMatch(/\bborder-[lr]\b/);
      expect(file).not.toContain('left-0');
      expect(file).not.toContain('text-left');
      expect(file).not.toContain('ml-1.5');
      expect(file).not.toContain('ml-2');
    }
  });
});
