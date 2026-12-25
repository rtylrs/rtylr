import { afterEach, describe, expect, it, vi } from 'vitest';
import type { GuideDocsPage } from '../../../packages/guide/src/catalogue/catalogue.ts';
import { guideDocsUrl } from '../../../packages/guide/src/docsUrl.ts';
import {
  getGuidePage,
  getGuidePages,
  guidePageContents,
  guidePageHtml,
  guidePagePath,
} from './guide';
import {
  directionOf,
  DOC_LANGUAGES,
  guideIndexPath,
  languageAlternates,
  localPath,
  pathInLanguage,
} from './languages';
import { moduleName, strings } from './strings';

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

describe('the guide index', () => {
  it('has one address in each language', () => {
    expect(DOC_LANGUAGES.map(guideIndexPath)).toEqual(['/guide/', '/fr/', '/ar/']);
  });

  it.each(DOC_LANGUAGES)('names itself and its translations to search engines in %s', (language) => {
    expect(languageAlternates(language, guideIndexPath)).toEqual({
      canonical: guideIndexPath(language),
      languages: { en: '/guide/', fr: '/fr/', ar: '/ar/' },
    });
  });
});

describe('"Read more" in the portal', () => {
  it.each(DOC_LANGUAGES)('opens every page and section of the docs in %s', (language) => {
    for (const { id, sections } of getGuidePages()) {
      const address = `https://docs.rtylr.com${guidePagePath(language, id)}`;
      expect(guideDocsUrl(id, language)).toBe(address);
      for (const { anchor } of sections) {
        expect(guideDocsUrl(`${id}.${anchor}`, language)).toBe(`${address}#${anchor}`);
      }
    }
  });
});

describe('guide page HTML', () => {
  const topic = (title: string, body: string, more = '') => {
    const text = { title, summary: `About ${title}`, body, more };
    return { en: text, fr: text, ar: text };
  };
  const page: GuideDocsPage = {
    id: 'hub.sample',
    module: 'hub',
    text: topic('Sample', 'Intro.', '## Phone\n\nPage text.\n\n### Notes'),
    sections: [
      {
        anchor: 'phone',
        text: topic('Phone & fax', 'One.', '## Notes\n\nTwo.\n\n### Tips'),
      },
      {
        anchor: 'notes-2',
        text: topic('Address', 'Three.', '## Notes\n\nFour.'),
      },
    ],
  };
  const headings = (html: string) =>
    [...html.matchAll(/<(h\d)(?: id="([^"]*)")?>(.*?)<\/h\d>/g)].map(([, tag, id, text]) => [
      tag,
      id,
      text,
    ]);

  it.each(DOC_LANGUAGES)('has one title and every section once, in order, in %s', (language) => {
    const account = getGuidePage(['hub', 'account']);
    if (!account) throw new Error('hub.account is missing');
    const html = guidePageHtml(account, language);
    expect(html.match(/<h1/g)).toHaveLength(1);
    expect(html.match(/id="login-history"/g)).toHaveLength(1);
    const anchors = [...html.matchAll(/<h2 id="([^"]*)"/g)].map(([, id]) => id);
    expect(anchors).toEqual(account.sections.map(({ anchor }) => anchor));
  });

  it('moves section headings down a level and never repeats an id', () => {
    expect(headings(guidePageHtml(page, 'en'))).toEqual([
      ['h1', undefined, 'Sample'],
      ['h2', 'phone-2', 'Phone'],
      ['h3', 'notes', 'Notes'],
      ['h2', 'phone', 'Phone &amp; fax'],
      ['h3', 'notes-3', 'Notes'],
      ['h4', 'tips', 'Tips'],
      ['h2', 'notes-2', 'Address'],
      ['h3', 'notes-4', 'Notes'],
    ]);
  });

  it('lists every second-level heading of the page in the contents, in page order', () => {
    expect(guidePageContents(page, 'en')).toEqual([
      { title: 'Phone', id: 'phone-2', level: 2 },
      { title: 'Phone & fax', id: 'phone', level: 2 },
      { title: 'Address', id: 'notes-2', level: 2 },
    ]);
  });

  it('repeats the contents in a closed list between the page summary and the text', () => {
    const html = guidePageHtml(page, 'ar');
    const list = html.match(/<details[\s\S]*?<\/details>/)?.[0] ?? '';
    expect(list).toMatch(/^<details class="[^"]*">/);
    expect(list).toContain(`<summary>${strings('ar').onThisPage}</summary>`);
    expect(
      [...list.matchAll(/<a href="#([^"]*)">(.*?)<\/a>/g)].map(([, id, text]) => [id, text])
    ).toEqual([
      ['phone-2', 'Phone'],
      ['phone', 'Phone &amp; fax'],
      ['notes-2', 'Address'],
    ]);
    expect(html.indexOf('About Sample')).toBeLessThan(html.indexOf(list));
    expect(html.indexOf(list)).toBeLessThan(html.indexOf('Intro.'));
  });

  it('shows the summary, the text and the further text of each topic in order', () => {
    const text = guidePageHtml(page, 'en').replace(/<[^>]*>/g, ' ');
    const parts = ['About Sample', 'Intro.', 'Page text.', 'About Phone &amp; fax', 'One.', 'Two.'];
    const positions = parts.map((part) => text.indexOf(part));
    expect(positions).not.toContain(-1);
    expect(positions).toEqual([...positions].sort((a, b) => a - b));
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
    expect(pathInLanguage('/', 'fr')).toBe('/fr/');
    expect(pathInLanguage('/faq/', 'fr')).toBe('/fr/');
    expect(pathInLanguage('/faq/', 'ar')).toBe('/ar/');
  });

  it('keeps the guide index, which is the home of French and Arabic', () => {
    expect(pathInLanguage('/guide/', 'fr')).toBe('/fr/');
    expect(pathInLanguage('/guide/', 'ar')).toBe('/ar/');
    expect(pathInLanguage('/fr/', 'en')).toBe('/guide/');
    expect(pathInLanguage('/ar/', 'en')).toBe('/guide/');
    expect(pathInLanguage('/ar', 'en')).toBe('/guide/');
    expect(pathInLanguage('/fr', 'ar')).toBe('/ar/');
    expect(pathInLanguage('/ar/', 'fr')).toBe('/fr/');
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
