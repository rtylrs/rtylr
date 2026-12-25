import { afterEach, describe, expect, it, vi } from 'vitest';
import { getGuidePage, getGuidePages } from './guide';
import { directionOf, localPath, pathInLanguage } from './languages';
import { moduleName } from './strings';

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

  it('keeps the guide page when the language changes', () => {
    expect(pathInLanguage('/guide/hub/account/', 'ar')).toBe('/ar/guide/hub/account/');
    expect(pathInLanguage('/ar/guide/hub/account/', 'fr')).toBe('/fr/guide/hub/account/');
    expect(pathInLanguage('/fr/guide/hub/account/', 'en')).toBe('/guide/hub/account/');
  });

  it('goes to the home of the language for a page only English has', () => {
    expect(pathInLanguage('/faq/', 'fr')).toBe('/fr/');
    expect(pathInLanguage('/guide/', 'ar')).toBe('/ar/');
    expect(pathInLanguage('/ar/', 'en')).toBe('/');
    expect(pathInLanguage('/fr', 'ar')).toBe('/ar/');
  });

  it('stays on the page when the language is already in use', () => {
    expect(pathInLanguage('/faq/', 'en')).toBe('/faq/');
    expect(pathInLanguage('/fr/guide/hub/account/', 'fr')).toBe('/fr/guide/hub/account/');
    expect(pathInLanguage('/ar/', 'ar')).toBe('/ar/');
  });

  it('keeps the section only on a translation of the same page', () => {
    expect(pathInLanguage('/guide/hub/account/', 'ar', '#phone')).toBe(
      '/ar/guide/hub/account/#phone'
    );
    expect(pathInLanguage('/fr/guide/hub/account/', 'fr', '#phone')).toBe(
      '/fr/guide/hub/account/#phone'
    );
    expect(pathInLanguage('/faq/', 'fr', '#is-there-an-api')).toBe('/fr/');
  });

  it('names the module that has no translated name', () => {
    expect(() => moduleName('fr', 'nothing')).toThrow('"nothing"');
  });

  it('reads Arabic right to left', () => {
    expect(directionOf('ar')).toBe('rtl');
    expect(directionOf('en')).toBe('ltr');
    expect(directionOf('fr')).toBe('ltr');
  });
});
