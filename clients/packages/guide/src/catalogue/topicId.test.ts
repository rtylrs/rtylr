import { describe, expect, it } from 'vitest';
import { moduleOfTopic, topicIdFromPath } from './topicId';

describe('topicIdFromPath', () => {
  it('maps hub/account/full-name.md to hub.account.full-name', () => {
    expect(topicIdFromPath('hub/account/full-name.md')).toBe('hub.account.full-name');
  });

  it('drops a trailing index', () => {
    expect(topicIdFromPath('hub/account/index.md')).toBe('hub.account');
  });

  it('rejects a path deeper than page and child', () => {
    expect(() => topicIdFromPath('hub/account/a/b.md')).toThrow('invalid topic id');
    expect(() => topicIdFromPath('hub/account/a/index.md')).not.toThrow();
  });

  it('rejects a single-segment path and uppercase or underscore segments', () => {
    const invalid = [
      'hub.md',
      'hub/index.md',
      'hub/Account.md',
      'hub/full_name.md',
      'hub/-name.md',
      'hub/name-.md',
      'hub/full--name.md',
      'hub/a.b.md',
      'hub//name.md',
      `hub/${'a'.repeat(117)}.md`,
    ];
    for (const path of invalid) {
      expect(() => topicIdFromPath(path), path).toThrow('invalid topic id');
    }
    expect(topicIdFromPath(`hub/${'a'.repeat(116)}.md`)).toHaveLength(120);
  });
});

describe('moduleOfTopic', () => {
  it('returns the first segment as the module', () => {
    expect(moduleOfTopic('hub.account.full-name')).toBe('hub');
  });
});
