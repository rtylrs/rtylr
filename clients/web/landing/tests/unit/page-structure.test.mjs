import { describe, it, before } from 'node:test';
import assert from 'node:assert/strict';
import { readFileSync, existsSync } from 'node:fs';
import { globSync } from 'node:fs';
import { fileURLToPath } from 'node:url';
import path from 'node:path';

import { LOCALISED_ROUTES, localisePath } from '../../lib/locales.ts';
import { INDUSTRY_IDS, PRODUCT_IDS } from '../../lib/solutions.ts';

// ---------------------------------------------------------------------------
// Standing gates, asserted against the build output rather than the source.
//
// The distinction matters and has been got wrong twice on this project:
// build-time artifacts do not exist in the source tree, and a source-tree
// grep concluded "missing" both times. Everything here reads dist/landing.
//
// These are the gates the SEO plan lists as non-negotiable, plus the two
// that were actually violated when they were first checked:
//
//   - exactly one <h1> per page, no skipped heading levels. Seven pages
//     failed this. Two of them failed because of a shared footer whose
//     column labels were <h3>, so /demo/ and /404/ went h1 -> h3 with
//     nothing wrong on the pages themselves.
//   - no price asserted in JSON-LD anywhere. rtylr publishes no prices.
//   - no FAQPage. Google removed the rich result in May 2026, and the
//     markup here had become the only copy of the answers in the served
//     HTML, which made deleting it a content regression until the visible
//     sections landed.
//   - FAQ answers present in the visible HTML, not only in a script tag.
// ---------------------------------------------------------------------------

const REPO = path.resolve(path.dirname(fileURLToPath(import.meta.url)), '../..');
const OUT = path.join(REPO, 'dist/landing');

const LD = /<script type="application\/ld\+json"[^>]*>(.*?)<\/script>/gs;
const HEADING = /<h([1-6])[^>]*>/g;

let pages = [];

before(() => {
  assert.ok(
    existsSync(OUT),
    `no build output at ${OUT}. Run \`pnpm build\` before \`pnpm test:unit\`.`
  );
  pages = globSync('**/index.html', { cwd: OUT })
    .map((rel) => rel.replaceAll(path.sep, '/'))
    .sort();
  // A silent zero here would make every test below vacuously pass, which
  // is the exact "check that cannot fail" this project keeps hitting.
  // 19 since the six module pages merged into /workspace/.
  assert.ok(pages.length >= 15, `expected 15+ exported pages, found ${pages.length}`);
});

const read = (p) => readFileSync(path.join(OUT, p), 'utf8');
const jsonLd = (html) => [...html.matchAll(LD)].map((m) => m[1]);
const stripScripts = (html) => html.replace(/<script.*?<\/script>/gs, '');

describe('heading structure', () => {
  it('every page has exactly one h1', () => {
    const offenders = pages
      .map((p) => [p, [...read(p).matchAll(HEADING)].filter((m) => m[1] === '1').length])
      .filter(([, n]) => n !== 1);
    assert.deepEqual(offenders, [], 'pages whose h1 count is not 1');
  });

  it('no page skips a heading level', () => {
    const offenders = [];
    for (const p of pages) {
      const levels = [...read(p).matchAll(HEADING)].map((m) => Number(m[1]));
      const skips = levels
        .slice(1)
        .map((lvl, i) => [levels[i], lvl])
        .filter(([prev, lvl]) => lvl > prev + 1);
      if (skips.length) offenders.push([p, skips[0]]);
    }
    assert.deepEqual(offenders, [], 'pages that jump more than one heading level');
  });
});

// Snippet bands. A title outside 25 to 65 characters or a description
// outside 110 to 170 gets rewritten or truncated by Google, so the two lines
// a searcher actually reads stop being the two lines we wrote.
//
// Two traps are baked in deliberately. Next stamps `data-next-head` on every
// head tag it owns, so a `<title>` pattern without an attribute allowance
// matches nothing and the whole gate passes on an empty set. And the served
// HTML is entity-encoded, so `&#x27;` has to be decoded before anything is
// counted or every description holding an apostrophe is measured wrong.
// Both are asserted below rather than assumed.
const TITLE = /<title[^>]*>(.*?)<\/title>/s;
const DESCRIPTION = /<meta name="description" content="(.*?)"/s;

const ENTITIES = { amp: '&', lt: '<', gt: '>', quot: '"', apos: "'", nbsp: ' ' };
const decode = (s) =>
  s
    .replace(/&#x([0-9a-f]+);/gi, (_, h) => String.fromCodePoint(parseInt(h, 16)))
    .replace(/&#(\d+);/g, (_, d) => String.fromCodePoint(Number(d)))
    .replace(/&(amp|lt|gt|quot|apos|nbsp);/g, (_, n) => ENTITIES[n]);

// /404/ is not indexable and has no snippet to win.
const SNIPPET_PAGES = () => pages.filter((p) => p !== '404/index.html');

describe('snippet lengths', () => {
  it('every indexable page has a non-empty title and description', () => {
    const missing = SNIPPET_PAGES().filter((p) => {
      const html = read(p);
      return !TITLE.exec(html)?.[1] || !DESCRIPTION.exec(html)?.[1];
    });
    assert.deepEqual(missing, [], 'a page with no title or description measures as zero, not as a failure');
  });

  it('every title is 25 to 65 characters', () => {
    const offenders = [];
    for (const p of SNIPPET_PAGES()) {
      const title = decode(TITLE.exec(read(p))?.[1] ?? '');
      const n = [...title].length;
      if (n < 25 || n > 65) offenders.push([p, n, title]);
    }
    assert.deepEqual(offenders, [], 'titles outside the 25 to 65 character band');
  });

  it('every meta description is 110 to 170 characters', () => {
    const offenders = [];
    for (const p of SNIPPET_PAGES()) {
      const desc = decode(DESCRIPTION.exec(read(p))?.[1] ?? '');
      const n = [...desc].length;
      if (n < 110 || n > 170) offenders.push([p, n, desc]);
    }
    assert.deepEqual(offenders, [], 'descriptions outside the 110 to 170 character band');
  });
});

describe('structured data', () => {
  it('every page emits at least one JSON-LD block', () => {
    const missing = pages.filter((p) => jsonLd(read(p)).length === 0);
    assert.deepEqual(missing, [], 'pages with no structured data');
  });

  it('every JSON-LD block parses', () => {
    for (const p of pages) {
      for (const block of jsonLd(read(p))) {
        assert.doesNotThrow(() => JSON.parse(block), `invalid JSON-LD on ${p}`);
      }
    }
  });

  it('no page asserts a price', () => {
    const offenders = [];
    for (const p of pages) {
      for (const block of jsonLd(read(p))) {
        for (const key of ['"price"', '"lowPrice"', '"highPrice"', '"priceCurrency"', '"Offer"']) {
          if (block.includes(key)) offenders.push([p, key]);
        }
      }
    }
    assert.deepEqual(offenders, [], 'rtylr publishes no prices, so none may be marked up');
  });

  it('no page emits FAQPage', () => {
    const offenders = pages.filter((p) => jsonLd(read(p)).some((b) => b.includes('"FAQPage"')));
    assert.deepEqual(offenders, [], 'the FAQ rich result was removed by Google in May 2026');
  });

  // The WebSite schema used to advertise a SearchAction pointing at
  // /search?q={search_term_string}. No such route is exported, so Google
  // followed the markup and logged a 404. Sitelinks search box, the only
  // feature the block fed, was retired, so there is nothing to restore.
  // Google rejects a Product that carries none of these three, and Search
  // Console reported /ar/hardware/ as invalid for exactly that on 25 Dec
  // 2026. rtylr publishes no price and has no reviews, so until it does no
  // page may call itself a Product at all.
  it('no page emits a Product that Google would reject', () => {
    const offenders = [];
    for (const p of pages) {
      for (const block of jsonLd(read(p))) {
        const doc = JSON.parse(block);
        for (const node of doc['@graph'] ?? [doc]) {
          if (node['@type'] !== 'Product') continue;
          if (node.offers || node.review || node.aggregateRating) continue;
          offenders.push(p);
        }
      }
    }
    assert.deepEqual(offenders, [], 'a Product needs offers, review or aggregateRating');
  });

  it('no page advertises a search endpoint', () => {
    const offenders = [];
    for (const p of pages) {
      for (const block of jsonLd(read(p))) {
        for (const needle of ['SearchAction', '/search?']) {
          if (block.includes(needle)) offenders.push([p, needle]);
        }
      }
    }
    assert.deepEqual(offenders, [], 'structured data must not point at a route the export lacks');
  });

  it('a legal page is not a software application', () => {
    const types = jsonLd(read('legal/privacy-policy/index.html'))
      .flatMap((b) => {
        const d = JSON.parse(b);
        return d['@graph'] ?? [d];
      })
      .map((n) => n['@type']);
    assert.ok(types.includes('WebPage'));
    assert.ok(!types.includes('SoftwareApplication'), 'privacy policy claimed to be an app');
    assert.ok(!types.includes('Product'));
  });

  // The six module pages merged into /workspace/ (rtylr#1488 follow-up), so
  // there is one product page left to carry a sub-category.
  it('the workspace page declares its applicationSubCategory', () => {
    const sub = jsonLd(read('workspace/index.html'))
      .flatMap((b) => {
        const d = JSON.parse(b);
        return d['@graph'] ?? [d];
      })
      .find((n) => n.applicationSubCategory)?.applicationSubCategory;
    assert.ok(sub, 'workspace has no applicationSubCategory');
  });

  // One page cannot rank for "POS system" and "payroll software" at once.
  // Each product and each business type has its own page, and each one says
  // what it is in its own schema.
  const nodesOf = (page) =>
    jsonLd(read(page)).flatMap((b) => {
      const d = JSON.parse(b);
      return d['@graph'] ?? [d];
    });

  it('every product page is exported with its own applicationSubCategory', () => {
    const seen = new Map();
    for (const id of PRODUCT_IDS) {
      const page = `${id}/index.html`;
      assert.ok(pages.includes(page), `${id} is not exported`);
      const sub = nodesOf(page).find((n) => n.applicationSubCategory)?.applicationSubCategory;
      assert.ok(sub, `${id} has no applicationSubCategory`);
      assert.ok(!seen.has(sub), `${id} shares "${sub}" with ${seen.get(sub)}`);
      seen.set(sub, id);
    }
  });

  it('a business-type page is a web page, not a software application', () => {
    for (const id of INDUSTRY_IDS) {
      const page = `${id}/index.html`;
      assert.ok(pages.includes(page), `${id} is not exported`);
      const types = nodesOf(page).map((n) => n['@type']);
      assert.ok(types.includes('WebPage'), `${id} has no WebPage node`);
      assert.ok(!types.includes('SoftwareApplication'), `${id} claims to be software`);
    }
  });

  it('every product and business-type page states what it does not do yet', () => {
    for (const id of [...PRODUCT_IDS, ...INDUSTRY_IDS]) {
      const html = stripScripts(read(`${id}/index.html`));
      assert.match(html, /<h2[^>]*>[^<]*(not do yet|not built yet)/i, `${id} has no limits section`);
    }
  });

  it('the workspace overview links to every product page', () => {
    // The header and footer link to them on every page, so only the page's
    // own content counts.
    const html = read('workspace/index.html')
      .replace(/<header class="[^"]*[Hh]eader.*?<\/header>/gs, '')
      .replace(/<footer.*?<\/footer>/s, '');
    for (const id of PRODUCT_IDS) {
      assert.ok(html.includes(`href="/${id}/"`), `workspace does not link to /${id}/`);
    }
  });
});

// rtylr is said "retailer", so people type what they hear. Search Console
// showed impressions for rtler, rtyr and rtyrr with no clicks. These pin the
// three places that tell a search engine those spellings mean this product.
describe('brand names', () => {
  const orgNodes = (html) =>
    jsonLd(html)
      .map((raw) => JSON.parse(raw))
      .flatMap((doc) => (doc['@graph'] ? doc['@graph'] : [doc]))
      .filter((n) => String(n['@id'] ?? '').endsWith('#organization') && n.sameAs);

  it('the home page states the Arabic spelling and the alternate names', () => {
    const html = read('index.html');
    const [org] = orgNodes(html);
    assert.ok(org, 'home page emits an Organization with sameAs');
    assert.ok(org.alternateName.includes('ريتيلر'), 'alternateName carries the Arabic spelling');
    assert.ok(org.sameAs.includes('https://x.com/tryrtylr'), 'sameAs carries the X profile');
  });

  it('every Organization node agrees with the home page', () => {
    const [home] = orgNodes(read('index.html'));
    const offenders = pages.filter((p) =>
      orgNodes(read(p)).some(
        (n) =>
          JSON.stringify(n.sameAs) !== JSON.stringify(home.sameAs) ||
          JSON.stringify(n.alternateName) !== JSON.stringify(home.alternateName)
      )
    );
    assert.deepEqual(offenders, []);
  });

  it('the home title names the country and the description the pronunciation', () => {
    const html = read('index.html');
    assert.match(decode(html.match(TITLE)[1]), /Lebanon/);
    assert.match(decode(html.match(DESCRIPTION)[1]), /retailer/);
  });

  it('the about page says the name out loud, in visible text', () => {
    const text = stripScripts(read('about/index.html'));
    for (const word of ['ريتيلر', 'rtlyr', 'retailer']) {
      assert.ok(text.includes(word), `about page mentions ${word}`);
    }
  });
});

// Target one is buyers in Lebanon. Search Console showed rtylr for "crm
// software lebanon" at position 24 on 26 Dec 2026 while the CRM title did
// not name the country. Flow, Insights and Caret are left out on purpose:
// nobody searches for those by country.
describe('buyer pages name the country in the title', () => {
  const BUYER_PAGES = [
    'pos', 'erp', 'crm', 'hr', 'finance', 'restaurants', 'retail', 'services', 'gyms',
  ];
  const COUNTRY = { '': 'Lebanon', 'ar/': 'لبنان', 'fr/': 'Liban' };

  for (const [prefix, word] of Object.entries(COUNTRY)) {
    it(`every buyer page under /${prefix} says ${word}`, () => {
      const missing = BUYER_PAGES.filter((id) => {
        const title = /<title[^>]*>(.*?)<\/title>/s.exec(read(`${prefix}${id}/index.html`));
        return !title || !title[1].includes(word);
      });
      assert.deepEqual(missing, []);
    });
  }
});

describe('FAQ answers reach a crawler', () => {
  // The point of removing FAQPage was that the questions were marked up
  // and rendered nowhere. If an answer is only inside a script tag, the
  // regression is back in the other direction.
  const CASES = [
    ['pricing/index.html', 'Upgrade and the new features unlock instantly'],
    ['workspace/index.html', 'stores them on the device'],
    ['workspace/index.html', 'Here they are one set of records'],
    ['index.html', 'so an update in one place shows up everywhere else'],
    ['demo/index.html', 'the questions a signup page cannot answer'],
  ];

  for (const [page, needle] of CASES) {
    it(`${page} carries its answer text outside any script tag`, () => {
      assert.ok(
        stripScripts(read(page)).includes(needle),
        `answer text missing from the visible HTML of ${page}`
      );
    });
  }
});

describe('Open Graph images', () => {
  // HelmetContainer derives /og/<slug>.png from the canonical, and
  // generate-og-images.mjs derives the same slug from the export path.
  // Two copies of one rule, which is the shape that drifts. This asserts
  // the declared image is a file that exists, so a mismatch fails here
  // instead of rendering a broken unfurl on a shared link.
  const ogOf = (html) => html.match(/<meta property="og:image" content="([^"]+)"/)?.[1];

  it('every page declares an og:image', () => {
    const missing = pages.filter((p) => !ogOf(read(p)));
    assert.deepEqual(missing, [], 'pages with no og:image');
  });

  it('every declared og:image exists in the build output', () => {
    const broken = [];
    for (const p of pages) {
      const url = ogOf(read(p));
      const rel = url.replace('https://rtylr.com/', '');
      if (!existsSync(path.join(OUT, rel))) broken.push([p, url]);
    }
    assert.deepEqual(broken, [], 'og:image URLs pointing at files that do not exist');
  });

  it('a translated page shows its own card, not the English one', () => {
    for (const route of LOCALISED_ROUTES) {
      for (const code of ['ar', 'fr']) {
        const at = localisePath(route, code);
        const slug = at.split('/').filter(Boolean).join('-');
        assert.equal(ogOf(read(`${at.slice(1)}index.html`)), `https://rtylr.com/og/${slug}.png`);
      }
    }
  });

  it('no two indexable pages share the same og:image', () => {
    // The defect this replaces: one og-default.png on all 24 pages, so
    // every shared link looked the same. 404 is allowed the default.
    const byImage = new Map();
    for (const p of pages.filter((x) => x !== '404/index.html')) {
      const url = ogOf(read(p));
      byImage.set(url, [...(byImage.get(url) ?? []), p]);
    }
    const shared = [...byImage].filter(([, ps]) => ps.length > 1);
    assert.deepEqual(shared, [], 'pages sharing an OG image');
  });

  it('the og image dimensions match the declared width and height', () => {
    // 1200x630 is asserted in the meta tags, so the PNGs must be that.
    // Read the IHDR chunk rather than trusting the generator.
    for (const p of pages) {
      const rel = ogOf(read(p)).replace('https://rtylr.com/', '');
      const buf = readFileSync(path.join(OUT, rel));
      assert.equal(buf.readUInt32BE(16), 1200, `${rel} width`);
      assert.equal(buf.readUInt32BE(20), 630, `${rel} height`);
    }
  });
});

describe('translated copy reaches the page', () => {
  // Two different failures, one per gate, and it is worth being exact
  // about which is which because they look identical on the page:
  //
  //   a key a component asks for that en.json does not define
  //     -> tests/unit/i18n-keys, at the source. NOT this gate: the key
  //        list here is derived from en.json, so a key missing from
  //        en.json is absent from both sides and cannot be compared.
  //
  //   a key that exists in en.json and still renders as its own name
  //     -> this gate. That is a resolution failure: the provider not
  //        mounted, a namespace not loaded, a build that dropped the
  //        locale file. The source looks perfectly correct.
  //
  // Verified by injecting "integrations.api.docs" into a built page.
  //
  // It checks for the EXACT keys en.json defines rather than for anything
  // shaped like a dotted word. The shape approach failed both ways: it
  // hardcoded five namespaces while the file grew to fourteen, so real
  // leaks went unseen, and it flagged a false positive, because
  // /integrations/ renders an API sample payload containing
  // "integrations.delivery.uber", which is page content and not a key.
  const KEYS = (() => {
    const flatten = (obj, prefix = '', out = []) => {
      for (const [k, v] of Object.entries(obj)) {
        const key = prefix ? `${prefix}.${k}` : k;
        if (v && typeof v === 'object' && !Array.isArray(v)) flatten(v, key, out);
        else out.push(key);
      }
      return out;
    };
    const en = JSON.parse(readFileSync(path.join(REPO, 'locales/en.json'), 'utf8'));
    return flatten(en);
  })();

  it('has keys to check against', () => {
    // Guards the whole check: an empty list would pass everything.
    assert.ok(KEYS.length > 100, `expected 100+ keys, found ${KEYS.length}`);
  });

  it('no page renders a raw translation key', () => {
    const offenders = [];
    for (const p of pages) {
      const visible = stripScripts(read(p)).replace(/<[^>]+>/g, ' ');
      for (const key of KEYS) {
        if (visible.includes(key)) offenders.push([p, key]);
      }
    }
    assert.deepEqual(offenders, [], 'untranslated keys rendered as their own name');
  });

  it('the footer still renders its English labels', () => {
    // The extraction moved hundreds of strings out of the markup. If the
    // provider ever stops resolving, the page does not crash, it just loses
    // its text, which is the kind of thing a build log never shows.
    const visible = stripScripts(read('workspace/index.html'));
    for (const label of ['PRODUCT', 'RESOURCES', 'DEVELOPERS', 'COMPANY', 'TERMS OF USE']) {
      assert.ok(visible.includes(label), `footer lost "${label}"`);
    }
  });
});

describe('optional third-party embeds', () => {
  it('does not load the Google publisher library before a visitor chooses', () => {
    for (const p of pages) {
      assert.ok(!read(p).includes('https://news.google.com/swg/js/v1/publisher.js'), p);
      assert.ok(!read(p).includes('google-add-preferred-source-btn'), p);
    }
  });
});

// lastmod was `new Date()` for every URL, so all 23 entries carried the build
// time and Google had no way to tell the day's new post from the legal page
// nobody touched. Two assertions, because either alone can pass on a broken
// sitemap: that the values are not uniform, and that the blog values are the
// dates the posts actually declare.
// Thin pages. /demo/ and /contact/ are where every CTA on the site points,
// and they were a heading and a form: 139 and 164 words of visible text.
// Google has nothing to match on a page that thin and an extractor has
// nothing to lift.
//
// The threshold is the one the audit script uses. This gate exists because
// every other check on that fix lives either in production or in a script
// that is not merged, so nothing here would notice the copy being deleted.
describe('page word counts', () => {
  const MINIMUM = 250;
  const COUNTED = ['demo/index.html', 'contact/index.html', 'blog/index.html'];

  const visibleWords = (html) =>
    stripScripts(html)
      .replace(/<style[\s\S]*?<\/style>/g, '')
      .replace(/<[^>]+>/g, ' ')
      .replace(/&[a-z]+;|&#x?[0-9a-f]+;/gi, ' ')
      .split(/\s+/)
      .filter(Boolean).length;

  for (const page of COUNTED) {
    it(`${page} carries more than ${MINIMUM} words of visible text`, () => {
      const n = visibleWords(read(page));
      assert.ok(n > MINIMUM, `${page} has ${n} visible words, under the ${MINIMUM} threshold`);
    });
  }
});

describe('sitemap lastmod', () => {
  const SITEMAP = path.join(OUT, 'sitemap-0.xml');
  let entries = [];

  before(() => {
    assert.ok(existsSync(SITEMAP), `no sitemap at ${SITEMAP}. Run \`pnpm build\` first.`);
    const xml = readFileSync(SITEMAP, 'utf8');
    entries = [...xml.matchAll(/<url>(.*?)<\/url>/gs)].map((m) => ({
      loc: /<loc>(.*?)<\/loc>/s.exec(m[1])?.[1] ?? '',
      lastmod: /<lastmod>(.*?)<\/lastmod>/s.exec(m[1])?.[1] ?? '',
    }));
    // Same guard as the page fixture: a zero-length parse would make every
    // assertion below vacuously true.
    assert.ok(entries.length >= 15, `expected 15+ sitemap URLs, found ${entries.length}`);
  });

  it('every URL carries a lastmod', () => {
    const missing = entries.filter((e) => !e.lastmod).map((e) => e.loc);
    assert.deepEqual(missing, [], 'sitemap URLs with no lastmod');
  });

  it('lastmod is not one uniform build timestamp', () => {
    const distinct = new Set(entries.map((e) => e.lastmod));
    assert.ok(
      distinct.size >= 2,
      `every URL shares lastmod ${[...distinct][0]}, which is the build time bug`
    );
  });

  it('each blog post carries the date it declares', () => {
    const dir = path.join(REPO, 'content/blog/posts');
    const posts = globSync('*/*.json', { cwd: dir }).map((f) =>
      JSON.parse(readFileSync(path.join(dir, f), 'utf8'))
    );
    assert.ok(posts.length > 0, 'no posts to check');
    const offenders = [];
    for (const post of posts) {
      const prefix = post.locale === 'en' ? '/blog/' : `/${post.locale}/blog/`;
      const entry = entries.find((e) => e.loc.endsWith(`${prefix}${post.slug}/`));
      assert.ok(entry, `${prefix}${post.slug}/ is missing from the sitemap`);
      const expected = new Date(post.dateModified || post.date).toISOString().slice(0, 10);
      if (entry.lastmod.slice(0, 10) !== expected) {
        offenders.push([post.slug, post.locale, entry.lastmod, expected]);
      }
    }
    assert.deepEqual(offenders, [], 'blog lastmod does not match the post file');
  });
});

describe('canonical URLs', () => {
  // /404/ is the one page that should not claim a canonical, because it
  // is not a page anyone should land on deliberately. It is excluded here
  // and held to the stricter rule below instead.
  const INDEXABLE = () => pages.filter((p) => p !== '404/index.html');

  it('every indexable page declares a canonical on rtylr.com', () => {
    const offenders = [];
    for (const p of INDEXABLE()) {
      const m = read(p).match(/<link rel="canonical" href="([^"]+)"/);
      if (!m || !m[1].startsWith('https://rtylr.com')) offenders.push([p, m?.[1] ?? null]);
    }
    assert.deepEqual(offenders, [], 'pages with a missing or off-host canonical');
  });

  it('every canonical ends in a trailing slash, matching the served URL', () => {
    // trailingSlash: true in next.config.js. A canonical without the
    // slash points at a URL that redirects, which is a self-inflicted
    // redirect on every page.
    const offenders = [];
    for (const p of INDEXABLE()) {
      const href = read(p).match(/<link rel="canonical" href="([^"]+)"/)?.[1];
      if (href && !href.endsWith('/')) offenders.push([p, href]);
    }
    assert.deepEqual(offenders, [], 'canonicals that do not match the served trailing-slash URL');
  });

  it('404 is noindex and claims no canonical', () => {
    const html = read('404/index.html');
    assert.match(html, /<meta name="robots" content="noindex/);
    assert.ok(!/<link rel="canonical"/.test(html), '404 should not claim to be canonical');
  });

  it('no indexable page carries a noindex', () => {
    const offenders = INDEXABLE().filter((p) => /content="noindex/.test(read(p)));
    assert.deepEqual(offenders, [], 'pages accidentally excluded from the index');
  });
});
