import { describe, expect, it } from 'vitest';
import {
  buildBars,
  dependencyArrows,
  flattenRows,
  groupBars,
  taskSpan,
  timelineWindow,
  type TimelineTask,
} from './timelineModel';

const task = (over: Partial<TimelineTask>): TimelineTask => ({
  id: '1',
  title: 'Task',
  done: false,
  ...over,
});

describe('taskSpan', () => {
  it('runs from start to due, or covers the one date there is', () => {
    expect(taskSpan(task({ startDate: '2026-11-20', dueDate: '2026-11-25' }))).toEqual({
      start: '2026-11-20',
      end: '2026-11-25',
    });
    expect(taskSpan(task({ dueDate: '2026-11-25T00:00:00Z' }))).toEqual({
      start: '2026-11-25',
      end: '2026-11-25',
    });
    expect(taskSpan(task({ startDate: '2026-11-26', dueDate: '2026-11-25' }))).toEqual({
      start: '2026-11-25',
      end: '2026-11-26',
    });
    expect(taskSpan(task({}))).toBeNull();
  });
});

describe('timelineWindow', () => {
  it('covers every bar with some room, and at least four weeks', () => {
    const days = timelineWindow(
      [task({ startDate: '2026-11-01', dueDate: '2026-12-31' })],
      '2026-11-25'
    );
    expect(days[0]).toBe('2026-10-30');
    expect(days[days.length - 1]).toBe('2027-01-07');
    expect(timelineWindow([], '2026-11-25')).toHaveLength(28);
  });
});

describe('rows and arrows', () => {
  const tasks = [
    task({
      id: 'a',
      title: 'Design',
      startDate: '2026-11-20',
      dueDate: '2026-11-22',
      assigneeId: '7',
    }),
    task({
      id: 'b',
      title: 'Build',
      startDate: '2026-11-23',
      dueDate: '2026-11-28',
      assigneeId: '8',
      dependencies: ['a', 'zz'],
    }),
    task({ id: 'c', title: 'Docs', dueDate: '2026-11-24' }),
  ];

  it('places bars from the window start and groups unassigned work last', () => {
    const bars = buildBars(tasks, '2026-11-18');
    expect(bars.map((b) => [b.task.id, b.offset, b.span])).toEqual([
      ['a', 2, 3],
      ['b', 5, 6],
      ['c', 6, 1],
    ]);
    const groups = groupBars(
      bars,
      'assignee',
      new Map([
        ['7', 'Zed'],
        ['8', 'Amal'],
      ]),
      'Unassigned'
    );
    expect(groups.map((g) => [g.label, g.bars.length])).toEqual([
      ['Amal', 1],
      ['Zed', 1],
      ['Unassigned', 1],
    ]);
  });

  it('draws an arrow only between bars on screen', () => {
    const rows = flattenRows(
      groupBars(buildBars(tasks, '2026-11-18'), 'none', new Map(), ''),
      false
    );
    expect(dependencyArrows(rows)).toEqual([
      { fromTaskId: 'a', toTaskId: 'b', fromRow: 0, toRow: 1, fromDay: 5, toDay: 5, late: false },
    ]);
  });
});

describe('late blockers', () => {
  const lateLinks = (tasks: TimelineTask[], windowStart = '2026-11-01') =>
    dependencyArrows(
      flattenRows(groupBars(buildBars(tasks, windowStart), 'none', new Map(), ''), false)
    ).map((arrow) => [arrow.fromTaskId, arrow.toTaskId, arrow.late]);
  const blocker = (over: Partial<TimelineTask>) =>
    task({ id: 'a', title: 'Design', startDate: '2026-11-05', dueDate: '2026-11-10', ...over });
  const blocked = (over: Partial<TimelineTask>) =>
    task({
      id: 'b',
      title: 'Build',
      startDate: '2026-11-11',
      dueDate: '2026-11-20',
      dependencies: ['a'],
      ...over,
    });

  it.each([
    ['the day after the blocker ends', '2026-11-11', false],
    ['the day the blocker ends', '2026-11-10', true],
    ['before the blocker ends', '2026-11-08', true],
    ['well after the blocker ends', '2026-11-15', false],
  ])('a task that starts %s', (_, startDate, late) => {
    expect(lateLinks([blocker({}), blocked({ startDate })])).toEqual([['a', 'b', late]]);
  });

  it('clears once the blocker or the blocked task is closed', () => {
    const startDate = '2026-11-08';
    expect(lateLinks([blocker({ done: true }), blocked({ startDate })])).toEqual([
      ['a', 'b', false],
    ]);
    expect(lateLinks([blocker({}), blocked({ startDate, done: true })])).toEqual([
      ['a', 'b', false],
    ]);
  });

  it('reads a single date as the bar does, and has no arrow without one', () => {
    expect(
      lateLinks([
        blocker({ startDate: undefined }),
        blocked({ startDate: undefined, dueDate: '2026-11-11' }),
      ])
    ).toEqual([['a', 'b', false]]);
    expect(lateLinks([blocker({ dueDate: undefined }), blocked({ dueDate: undefined })])).toEqual([
      ['a', 'b', false],
    ]);
    expect(
      lateLinks([
        blocker({ startDate: undefined }),
        blocked({ startDate: undefined, dueDate: '2026-11-09' }),
      ])
    ).toEqual([['a', 'b', true]]);
    expect(lateLinks([blocker({ startDate: undefined, dueDate: undefined }), blocked({})])).toEqual(
      []
    );
  });

  it('compares the real dates of bars that begin before the window', () => {
    const tasks = [
      blocker({ startDate: '2026-01-05', dueDate: '2026-10-10' }),
      blocked({ startDate: '2026-10-11' }),
    ];
    expect(lateLinks(tasks)).toEqual([['a', 'b', false]]);
  });

  it('marks only the late one of two blockers, and puts it last so it is drawn on top', () => {
    expect(
      lateLinks([
        blocker({ dueDate: '2026-11-12' }),
        task({ id: 'c', title: 'Copy', startDate: '2026-11-06', dueDate: '2026-11-07' }),
        blocked({ dependencies: ['a', 'c'] }),
      ])
    ).toEqual([
      ['c', 'b', false],
      ['a', 'b', true],
    ]);
  });
});
