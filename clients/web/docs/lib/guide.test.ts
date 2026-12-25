import { afterEach, describe, expect, it, vi } from 'vitest';
import { getGuidePage, getGuidePages } from './guide';
import { directionOf, localPath } from './languages';

afterEach(() => {
  vi.restoreAllMocks();
});

describe('guide pages', () => {
  it('finds a page by its address segments', () => {
    const page = getGuidePage(['hub', 'account']);
    expect(page?.id).toBe('hub.account');
    expect(page?.text.ar.title).toBeTruthy();
    expect(getGuidePages().map(({ id }) => id)).toContain('hub.account');
  });

  it('finds nothing for an unknown address', () => {
    expect(getGuidePage(['hub', 'nothing'])).toBeUndefined();
    expect(getGuidePage([])).toBeUndefined();
  });

  it('names the command to run when the guide is not built', () => {
    vi.spyOn(process, 'cwd').mockReturnValue('/nowhere/web/docs');
    expect(() => getGuidePages()).toThrow('pnpm --filter @voxire/guide build');
  });
});

describe('languages', () => {
  it('prefixes every language but English', () => {
    expect(localPath('en', '/faq/')).toBe('/faq/');
    expect(localPath('fr', '/guide/hub/account/')).toBe('/fr/guide/hub/account/');
    expect(localPath('ar', '/guide/')).toBe('/ar/guide/');
  });

  it('reads Arabic right to left', () => {
    expect(directionOf('ar')).toBe('rtl');
    expect(directionOf('en')).toBe('ltr');
    expect(directionOf('fr')).toBe('ltr');
  });
});
