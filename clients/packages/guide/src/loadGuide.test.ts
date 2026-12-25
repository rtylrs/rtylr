import { afterEach, describe, expect, it, vi } from 'vitest';
import { loadCachedGuideModule, loadGuideModule, resetGuideCache } from './loadGuide';
import type { GuideLoader } from './types';

const text = { 'hub.home': { title: 'Home', summary: 'Start here.', body: 'Your day.' } };

describe('loadGuideModule', () => {
  it('resolves an empty object for a module with no generated file', async () => {
    await expect(loadGuideModule('en', 'no-such-module')).resolves.toEqual({});
    await expect(loadGuideModule('de', 'no-such-module')).resolves.toEqual({});
  });
});

describe('loadCachedGuideModule', () => {
  afterEach(resetGuideCache);

  it('loads each language and module once', async () => {
    const load = vi.fn<GuideLoader>(async () => text);

    await Promise.all([
      loadCachedGuideModule(load, 'en', 'hub'),
      loadCachedGuideModule(load, 'en', 'hub'),
      loadCachedGuideModule(load, 'ar', 'hub'),
    ]);

    expect(load.mock.calls).toEqual([
      ['en', 'hub'],
      ['ar', 'hub'],
    ]);
  });

  it('tries again after a failed load', async () => {
    const load = vi
      .fn<GuideLoader>()
      .mockRejectedValueOnce(new Error('offline'))
      .mockResolvedValueOnce(text);

    await expect(loadCachedGuideModule(load, 'en', 'hub')).rejects.toThrow('offline');
    await expect(loadCachedGuideModule(load, 'en', 'hub')).resolves.toBe(text);
  });
});
