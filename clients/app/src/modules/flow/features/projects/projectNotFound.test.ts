import fs from 'node:fs';
import path from 'node:path';
import { describe, expect, it } from 'vitest';

/**
 * A 500 is not a 404, and the sentence has to differ.
 *
 * `useCurrentProject` returned only `{ project, isLoading }`, so a failed
 * projects request left `project` undefined once `isLoading` cleared, and both
 * screens rendered the hardcoded English "Project not found." That told a user
 * their project had been deleted when the server had merely failed.
 *
 * These are source assertions because the branch is reached through a query
 * hook two levels up; what the screens show then is covered by the suite of
 * ProjectUnavailable, which every one of them renders.
 */
const SCREENS = ['ProjectDashboard.tsx', 'ProjectTimeline.tsx'] as const;
const DIR = __dirname;

describe('a failed project load is not a missing project', () => {
  it('useCurrentProject reports the failure separately from the data', () => {
    const source = fs.readFileSync(path.join(DIR, 'useCurrentProject.ts'), 'utf8');
    expect(source).toContain('const listFailed = hasQueryFailed(projectsQuery)');
    expect(source).toContain('loadFailed: listFailed');
    expect(source).toContain('projectsQuery.refetch');
  });

  it.each(SCREENS)('%s renders the failure notice rather than a not-found line', (screen) => {
    const source = fs.readFileSync(path.join(DIR, screen), 'utf8');
    expect(source).toContain('if (projectLoadFailed || tasksLoadFailed)');
    expect(source).toContain('<ListLoadFailed');
  });

  it.each(SCREENS)('%s no longer hardcodes the English sentence', (screen) => {
    const source = fs.readFileSync(path.join(DIR, screen), 'utf8');
    // Comments stripped first: the comment explaining the fix quotes the old
    // sentence, and a naive search for it matches that rather than any code.
    const code = source
      .replace(/\/\*[\s\S]*?\*\//g, '')
      .split('\n')
      .filter((line) => !line.trim().startsWith('//'))
      .join('\n');
    expect(code).not.toContain('Project not found.');
    expect(code).toContain('<ProjectUnavailable');
  });

  it.each(SCREENS)('%s decides about the project before its own requests', (screen) => {
    // Order matters: a project in another business has its tasks refused too,
    // which read as a failed load before the screen got to the project.
    const source = fs.readFileSync(path.join(DIR, screen), 'utf8');
    expect(source.indexOf('if (!project)')).toBeLessThan(
      source.indexOf('if (projectLoadFailed || tasksLoadFailed)')
    );
  });
});
