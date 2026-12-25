import { marked } from 'marked';
import { describe, expect, it } from 'vitest';
import { getAllDocs, getSearchEntries } from './content';
import { getGuidePages } from './guide';
import { getTableOfContents, renderMarkdown, slugifyHeading } from './markdown';

const renderedIds = (html: string) => [...html.matchAll(/<h\d id="([^"]*)"/g)].map(([, id]) => id);

describe('slugifyHeading', () => {
  it('keeps the ids English headings have', () => {
    expect(slugifyHeading('Shipping Zones & Methods')).toBe('shipping-zones-methods');
    expect(slugifyHeading('1. Create your `organization`')).toBe('1-create-your-organization');
  });

  it('keeps Arabic and accented letters', () => {
    expect(slugifyHeading('سجل تسجيل الدخول')).toBe('سجل-تسجيل-الدخول');
    expect(slugifyHeading('Sécurité')).toBe('sécurité');
    expect(slugifyHeading('Sécurité'.normalize('NFD'))).toBe('sécurité'.normalize('NFD'));
  });
});

describe('heading ids', () => {
  const body = '## Notes\n\nFirst.\n\n```\n## Not a heading\n```\n\n### Notes\n\n## Notes 2';

  it('numbers equal headings in the table of contents', () => {
    expect(getTableOfContents(body)).toEqual([
      { title: 'Notes', id: 'notes', level: 2 },
      { title: 'Notes', id: 'notes-2', level: 3 },
      { title: 'Notes 2', id: 'notes-2-2', level: 2 },
    ]);
  });

  it('gives the rendered headings the same ids', () => {
    expect(renderedIds(renderMarkdown(body))).toEqual(['notes', 'notes-2', 'notes-2-2']);
  });

  it('matches the contents to the page for every existing doc', () => {
    for (const doc of getAllDocs()) {
      const inPage = marked
        .lexer(doc.body)
        .filter((token) => token.type === 'heading' && (token.depth === 2 || token.depth === 3));
      const ids = renderedIds(renderMarkdown(doc.body));
      const contents = getTableOfContents(doc.body);
      expect(contents).toHaveLength(inPage.length);
      expect(ids).toEqual(expect.arrayContaining(contents.map((item) => item.id)));
      expect(new Set(ids).size).toBe(ids.length);
    }
  });

  it('builds the id from the heading text, not from escaped HTML', () => {
    expect(renderedIds(renderMarkdown('## Refunds & Voids'))).toEqual(['refunds-voids']);
  });
});

describe('getSearchEntries', () => {
  const guideEntries = getGuidePages().reduce((count, page) => count + 1 + page.sections.length, 0);

  it('holds only the guide in Arabic, with Arabic titles and addresses', () => {
    const entries = getSearchEntries('ar');
    expect(entries).toHaveLength(guideEntries);
    for (const entry of entries) {
      expect(entry.title).toMatch(/\p{Script=Arabic}/u);
      expect(entry.route).toMatch(/^\/ar\/guide\//);
    }
  });

  it('holds the 16 existing pages beside the guide in English', () => {
    const routes = getSearchEntries('en').map((entry) => entry.route);
    expect(routes).toHaveLength(16 + guideEntries);
    expect(routes).toContain('/faq');
    expect(routes).toContain('/guide/hub/account/');
  });

  it('links a section to its anchor on the page', () => {
    const page = getGuidePages().find((candidate) => candidate.sections.length > 0);
    expect(page).toBeDefined();
    if (!page) return;
    const [section] = page.sections;
    expect(getSearchEntries('fr')).toContainEqual({
      title: section.text.fr.title,
      description: section.text.fr.summary,
      route: `/fr/guide/${page.id.replace('.', '/')}/#${section.anchor}`,
    });
  });
});
