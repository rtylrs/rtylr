/**
 * The locale registry. One source of truth for which languages exist,
 * which are shipped, and what each one needs in the document.
 *
 * Everything derives from this: the routes that get exported, the `lang`
 * and `dir` on `<html>`, the hreflang set in the sitemap, and the language
 * switcher. Nothing else may keep its own list, because a second list is
 * how a locale ends up in the sitemap without a route behind it.
 *
 * ## `shipped` is the gate, and it is the important part
 *
 * A locale route that renders English under its own `lang` declaration is a
 * doorway page. Google's own words: "Localized versions of a page are only
 * considered duplicates if the main content of the page remains
 * untranslated." So the flag is not a feature toggle, it is a promise that
 * the copy exists.
 *
 * `shipped: false` means:
 *   - no route is exported for it
 *   - it is absent from the sitemap and from every hreflang set
 *   - the language switcher does not offer it
 *
 * Flip one to `true` only when `locales/<code>.json` actually covers the
 * pages being shipped, and the copy has been through the review its
 * language requires. `tests/unit/locales.test.mjs` asserts the coupling
 * both ways: nothing unshipped may appear in the build, and anything
 * shipped must have enough translated keys to be worth serving.
 *
 * Arabic and French are written, not translated. A translated page reads
 * like one and ranks like one.
 */

export interface Locale {
  /** ISO 639-1 code. Also the URL segment, except for the default. */
  code: 'en' | 'ar' | 'fr';
  /** Value for the `lang` attribute. */
  htmlLang: string;
  /** Writing direction. Drives `dir` and the logical-property stylesheet. */
  dir: 'ltr' | 'rtl';
  /** Name in its own language, for the switcher. */
  endonym: string;
  /** og:locale. Underscore form, not the hyphen form hreflang uses. */
  ogLocale: string;
  /**
   * Whether this locale is served. See the note above: this is a claim
   * that the copy exists, not a feature flag.
   */
  shipped: boolean;
  /**
   * Route prefixes served in this locale while the rest of the site is not.
   * Each prefix owns its content and its own route files, so the pages
   * behind `shipped` (home, pricing, legal) stay out of the export.
   */
  sections?: string[];
}

/**
 * The default locale is served from the root, not from `/en/`. Two URLs
 * for the same content is a canonical problem, and the site has been on
 * `/` since launch.
 */
export const DEFAULT_LOCALE = 'en' as const;

export const LOCALES: Locale[] = [
  {
    code: 'en',
    htmlLang: 'en',
    dir: 'ltr',
    endonym: 'English',
    ogLocale: 'en_US',
    shipped: true,
  },
  {
    code: 'ar',
    htmlLang: 'ar',
    dir: 'rtl',
    endonym: 'العربية',
    ogLocale: 'ar_AR',
    // locales/ar.json covers every key behind LOCALISED_ROUTES, and the
    // rendered pages were read by a Lebanese native reader and checked
    // right to left at 390px before this was turned on.
    shipped: true,
    // The blog is the exception, decided 2026-11-19: its Arabic posts are
    // written per post rather than read out of ar.json, and they ship on the
    // automated gates in tests/unit/blog.test.mjs.
    sections: ['/blog/'],
  },
  {
    code: 'fr',
    htmlLang: 'fr',
    dir: 'ltr',
    endonym: 'Français',
    ogLocale: 'fr_FR',
    // Shipped 2026-12-25 on the owner's decision. locales/fr.json was
    // rewritten key by key against the English, because the earlier French
    // predated the English corrections and claimed features the product
    // does not have. It has not had a native reader's review yet.
    shipped: true,
    // French posts are per-post files, exactly like Arabic.
    sections: ['/blog/'],
  },
];

export const shippedLocales = (): Locale[] => LOCALES.filter((l) => l.shipped);

const withSlash = (path: string): string => (path.endsWith('/') ? path : `${path}/`);

/** Whether a bare route sits inside a section this locale serves on its own. */
export const inServedSection = (path: string, locale: Locale): boolean =>
  (locale.sections ?? []).some((prefix) => withSlash(path).startsWith(prefix));

/** Locales that serve a given section, the default first. */
export const localesServing = (path: string): Locale[] =>
  LOCALES.filter((l) => l.shipped || inServedSection(path, l));

/**
 * The routes a non-default locale actually covers.
 *
 * This exists because `shipped` is per locale but coverage is per page. The
 * first version of `alternatesFor` took only a path, so the moment a second
 * locale shipped it would have advertised an alternate for all 21 pages in
 * both languages while only these were translated. Fourteen of those URLs
 * would 404, and Google drops a hreflang set that fails to reciprocate
 * silently and in full, so the whole annotation would have been worth
 * nothing while looking correct in the sitemap.
 *
 * Paths are the canonical trailing-slash form, matching what the export
 * serves. Add a route here only when its namespace is complete in every
 * shipped locale.
 *
 * The legal pages (terms, privacy policy, security) and the Trust Center
 * are translated as full authoritative text, not machine-flagged drafts -
 * see components/legal/LegalArticle.tsx for how the legal pages' inline
 * markup survives translation intact.
 */
export const LOCALISED_ROUTES: string[] = [
  '/',
  '/pricing/',
  '/contact/',
  '/legal/terms/',
  '/legal/privacy-policy/',
  '/legal/security/',
  '/trust/',
  '/about/',
  '/workspace/',
  '/pos/',
  '/erp/',
  '/crm/',
  '/hr/',
  '/finance/',
  '/flow/',
  '/insights/',
  '/caret/',
  '/restaurants/',
  '/retail/',
  '/services/',
  '/gyms/',
  '/integrations/',
  '/hardware/',
  '/partners/',
  '/support/',
];

/** Whether one route is translated in the non-default locales. */
export const isLocalisedRoute = (path: string): boolean => {
  const norm = path === '/' ? '/' : `${path.replace(/\/$/, '')}/`;
  return LOCALISED_ROUTES.includes(norm);
};

export const findLocale = (code: string): Locale | undefined =>
  LOCALES.find((l) => l.code === code);

/**
 * Which locale a pathname belongs to, from the first segment.
 *
 * Only shipped locales are recognised. An unshipped prefix is not a locale
 * route, so `/ar/pricing/` reads as the default locale, which is correct:
 * that route does not exist and should not be claimed. A locale that serves
 * one section is recognised inside that section and nowhere else.
 */
export function localeFromPath(pathname: string): Locale {
  const clean = pathname.split(/[?#]/)[0];
  const [first, ...rest] = clean.split('/').filter(Boolean);
  const candidate = first ? LOCALES.find((l) => l.code === first) : undefined;
  const served =
    candidate && (candidate.shipped || inServedSection(`/${rest.join('/')}/`, candidate));
  return served ? candidate : (findLocale(DEFAULT_LOCALE) as Locale);
}

/**
 * The URL path for one route in one locale. The default locale keeps the
 * bare path; others take a prefix.
 *
 *   ('/pricing/', 'en') -> '/pricing/'
 *   ('/pricing/', 'ar') -> '/ar/pricing/'
 *   ('/', 'ar')         -> '/ar/'
 */
export function localisePath(path: string, code: string): string {
  const clean = path.startsWith('/') ? path : `/${path}`;
  if (code === DEFAULT_LOCALE) return clean;
  return clean === '/' ? `/${code}/` : `/${code}${clean}`;
}

/**
 * The nav's href for one route in one locale: localised if the route has a
 * translation, left as the bare English path otherwise. Nav data (header,
 * footer) mixes translated routes (`/pricing/`) with routes that only exist
 * in English (`/hr/`, `/blog/`) - localising the latter would link to a
 * page that does not exist in that locale.
 */
export function navPath(path: string, code: string): string {
  const locale = findLocale(code);
  if (!locale) return path;
  const [route, query = ''] = path.split('?');
  const suffix = query ? `?${query}` : '';
  // A locale that serves one section has no translated home or pricing page
  // to link to, so everything outside that section keeps its English path.
  if (inServedSection(route, locale)) return localisePath(withSlash(route), code) + suffix;
  if (!locale.shipped) return path;
  return isLocalisedRoute(route) ? localisePath(route, code) + suffix : path;
}

/**
 * navPath for a path that may carry a `#fragment` (an in-page anchor into a
 * translated document, e.g. `/legal/security#program`). The fragment is
 * split off before the route lookup - isLocalisedRoute normalises trailing
 * slashes on the whole string, which would never match with a fragment
 * still attached - then reattached to the localised path.
 */
export function navPathWithHash(path: string, code: string): string {
  const [route, hash] = path.split('#');
  const localised = navPath(route, code);
  return hash ? `${localised}#${hash}` : localised;
}

/**
 * The inverse of localisePath: strips a shipped, non-default locale prefix
 * back to the bare route.
 *
 *   ('/ar/pricing/', ) -> '/pricing/'
 *   ('/pricing/', )    -> '/pricing/'   (already bare)
 *   ('/ar/', )         -> '/'
 *
 * Exists because alternatesFor() and isLocalisedRoute() key off the bare
 * route, but next-sitemap's transform() sees the real, already-localised
 * path for every URL in the export - including the /ar/ and /fr/ ones
 * themselves. Calling alternatesFor() on '/ar/pricing/' directly matches
 * nothing in LOCALISED_ROUTES, so those pages got an empty alternate set:
 * hreflang without reciprocity, which Google discards in full.
 */
export function basePathOf(path: string): string {
  const locale = localeFromPath(path);
  if (locale.code === DEFAULT_LOCALE) return path;
  const stripped = path.replace(new RegExp(`^/${locale.code}(?=/|$)`), '');
  return stripped === '' ? '/' : stripped;
}

/**
 * Where a language link leads from the page being read: the same page when
 * that language has it, its blog when the post is not written there, and its
 * home page otherwise.
 *
 * A blog page exists per language only where a post was written, which this
 * module cannot know, so the page passes its own `alternates`.
 */
export function languageHref(
  asPath: string,
  code: string,
  alternates: { locale: string; path: string }[] = []
): string {
  const path = withSlash(asPath.split(/[?#]/)[0]);
  if (localeFromPath(path).code === code) return path;
  const base = basePathOf(path);
  if (base.startsWith('/blog/')) {
    return alternates.find((a) => a.locale === code)?.path ?? localisePath('/blog/', code);
  }
  return localisePath(isLocalisedRoute(base) ? base : '/', code);
}

/**
 * The hreflang set for one route: every shipped locale, including itself,
 * plus x-default.
 *
 * Self-reference and reciprocity are not optional. Google ignores a set
 * where any member fails to point back, and it does so silently, which is
 * the worst failure mode available. Generating the whole set from one
 * function is the only arrangement that cannot drift page by page.
 *
 * Returns an empty array while only one locale ships: a set of one is
 * noise, and next-sitemap would emit an alternate pointing at the page
 * itself and nothing else.
 */
export function alternatesFor(path: string, siteUrl = 'https://rtylr.com'): {
  hreflang: string;
  href: string;
}[] {
  const shipped = shippedLocales();
  if (shipped.length < 2) return [];

  // A page nobody translated has no alternates. Emitting them would point
  // at URLs that do not exist, and one broken member voids the whole set.
  if (!isLocalisedRoute(path)) return [];

  const set = shipped.map((l) => ({
    hreflang: l.htmlLang,
    href: `${siteUrl}${localisePath(path, l.code)}`,
  }));
  // x-default points at the default locale, for a visitor whose language
  // matches nothing shipped.
  set.push({ hreflang: 'x-default', href: `${siteUrl}${localisePath(path, DEFAULT_LOCALE)}` });
  return set;
}

/**
 * The `[locale]` route table for the static export.
 *
 * With `output: 'export'` there is no server, so Next's built-in i18n is not
 * available and the localised URLs have to be real exported paths. This
 * builds that path list from the registry, which is the whole point: an
 * unshipped locale cannot produce a route, and an untranslated page cannot
 * either, because both come from the same two lists the sitemap reads.
 *
 * Why a `pages/[locale]/` tree of thin re-exports rather than the
 * alternatives. Duplicating each page under `pages/ar/` and `pages/fr/`
 * means three copies of every page to keep in step, which is the drift this
 * codebase has been removing all week. Moving to the app router for its
 * `[locale]` segment is the better long-term shape and far too large a
 * change to make as a side effect of shipping two languages. Thin
 * re-exports keep one component per page and put the locale in the URL.
 *
 * The default locale is deliberately absent from the generated paths: it is
 * served from the root, and emitting `/en/pricing/` as well would be two
 * URLs for one page.
 */

export interface LocaleRouteParams {
  locale: string;
  /** Path segments after the locale, empty for the locale root. */
  slug: string[];
}

/** Route segments for one localised path, minus the leading slash. */
const segmentsOf = (route: string): string[] => route.split('/').filter(Boolean);

/**
 * Every `[locale]` path the export should produce: each shipped
 * non-default locale crossed with each translated route.
 *
 * Returns an empty list while only the default locale ships, which is what
 * keeps `/ar/` and `/fr/` out of the build until their copy is reviewed.
 */
export function localeRouteParams(): LocaleRouteParams[] {
  return shippedLocales()
    .filter((l) => l.code !== DEFAULT_LOCALE)
    .flatMap((l) => LOCALISED_ROUTES.map((route) => ({ locale: l.code, slug: segmentsOf(route) })));
}

/**
 * The un-prefixed route a `[locale]` param set corresponds to, in the
 * canonical trailing-slash form. `{ locale: 'ar', slug: ['pricing'] }`
 * becomes `/pricing/`, which is the key the page components and the OG
 * image slug are both derived from.
 */
export function baseRouteOf(slug: string[] | undefined): string {
  const parts = (slug ?? []).filter(Boolean);
  return parts.length ? `/${parts.join('/')}/` : '/';
}
