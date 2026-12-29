import { expect, it } from 'vitest';
import { isReleased, PUBLISHED_PAGES } from './released';
import pages from '../generated/docs.json';

it('releases children only with their exact page', () => {
  expect(isReleased('hub.account')).toBe(true);
  expect(isReleased('hub.account.phone')).toBe(true);
  expect(isReleased('hub.accounting')).toBe(false);
  expect(isReleased('flow.board')).toBe(false);
});

it('exports only published guide pages to docs', () => {
  expect(pages.map((page) => page.id).sort()).toEqual([...PUBLISHED_PAGES].sort());
});
