# Guide Markers, Plan 2: Docs Pages and "Read more"

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Every guide marker's pop-up links to a full help page on docs.rtylr.com in the reader's language, and the Help button appears only where it has markers to show, Settings included.

**Architecture:** The guide build writes one extra file, `docs.json`, holding every topic in three languages. The docs site reads that file at build time and renders one page per screen, with each field and button as an anchored section. English keeps its current addresses; French and Arabic live under `/fr` and `/ar`, each with its own root layout so `lang` and `dir` are correct in the static HTML.

**Tech Stack:** Next.js 16 static export, `marked`, React 19, Vitest, Playwright, the existing `@voxire/guide` package.

**Spec:** `docs/superpowers/specs/2026-12-25-in-app-guide-markers-design.md`

**This is plan 2 of 4 for phase 1.** Not in this plan: Help Center search (plan 3), and content for screens other than Settings, Account (plan 4).

## Changes from the spec, for Abed to confirm

1. **The 16 existing English docs pages are not translated here.** They contain claims the spec forbids. `faq.txt` states SOC 2 compliance and regular penetration testing, while the landing site says it does not establish a completed SOC 2 examination. `faq.txt` also says the admin interface is English only, and `apps/hub.txt` promises an audit trail that cannot be deleted. Translating them would publish each claim three times. They stay in English, and French and Arabic readers get a link labelled as English. Correcting them against the code is its own task.
2. **The Help button shows only where markers exist.** Today it is in the top bar of every page but does nothing outside Settings, Account. Flow, Insights and Caret get the button when they get content, not before.

## Global Constraints

- Worktree `/Users/abedamouneh/Development/rtylr-guide-docs`, branch `feat/guide-docs-pages`. Read `AGENTS.md` first.
- pnpm only, run as `pnpm -C clients ...`. No new dependencies.
- `src/generated/` and `voxie/gen/` are generated. Never edit or commit them.
- All interface text in `en`, `fr` and `ar` together. New French and Arabic copy is checked with the `french-copy-review` and `arabic-copy-review` skills before it is committed.
- Works at 390px. `min-width` only in new CSS. Touch targets at least 44 by 44 pixels. Logical properties for direction.
- No hardcoded colours in new code, no `any`, no `@ts-ignore`, no commented-out code, no em dashes in new text.
- Existing English docs addresses keep working unchanged.
- Commits: one per file or logical unit, short imperative subject, no prefixes, no attribution lines. Push only when asked.
- Before any merge: fetch `origin/main` and stop if both sides changed a `package.json`, lockfile, workspace or Cargo file. Reinstall and retest first.

## Review Focus

1. A French or Arabic heading becomes a link target: the anchor is not empty and two equal headings do not share one. Owned by Task 2.
2. A reader opens "Read more" for a field: the docs page scrolls to that field and the sticky header does not cover it. Owned by Tasks 4 and 7.
3. A new field topic is added but its page does not list it: the guide build fails and names the topic. Owned by Task 1.
4. The app language is one the docs do not have (`fr-CA`, or an unknown code): the link opens French or English, never a missing page. Owned by Task 5.
5. All markers on a page are dismissed: the Help button must still be there, because it is how they come back. Owned by Task 6.

---

## Delivery

Two pull requests, so no link ever points at a page that is not live:

- **PR A, docs site:** Tasks 1 to 4. Merge, then confirm `https://docs.rtylr.com/ar/guide/hub/account/` answers 200.
- **PR B, portal:** Tasks 5 to 7. Opened only after PR A is confirmed live.

## Addresses

| Topic                       | English                             | Arabic                                 |
| --------------------------- | ----------------------------------- | -------------------------------------- |
| `hub.account`               | `/guide/hub/account/`               | `/ar/guide/hub/account/`               |
| `hub.account.login-history` | `/guide/hub/account/#login-history` | `/ar/guide/hub/account/#login-history` |

Anchors use the topic id, not the translated title, so one link works in every language.

---

### Task 1: The guide build writes docs data

**Files:**

- Modify: `clients/packages/guide/src/catalogue/frontmatter.ts`, `topicId.ts`, `catalogue.ts`, `clients/packages/guide/node/build.ts`
- Modify: `clients/packages/guide/content/en/hub/account/index.md`
- Test: `frontmatter.test.ts`, `topicId.test.ts`, `catalogue.test.ts` in the same folder

**Interfaces:**

- Produces: `src/generated/docs.json`, typed as

```ts
export interface GuideDocsTopic {
  title: string;
  summary: string;
  body: string;
  more: string;
}
export interface GuideDocsPage {
  id: string; // 'hub.account'
  module: string; // 'hub'
  text: Record<GuideLanguage, GuideDocsTopic>;
  sections: { anchor: string; text: Record<GuideLanguage, GuideDocsTopic> }[];
}
export function docsPages(topics: CatalogueTopic[]): GuideDocsPage[]; // catalogue.ts
```

- `CatalogueTopic` gains `sections: string[]`, read from the English page file only.

It must sit directly in `generated/`, not in a subfolder: `loadGuide.ts` globs `./generated/*/*.json` and would otherwise ship it inside the portal. `build.ts` deletes JSON it did not write, so add it to the same map.

- [ ] **Step 1: Write failing tests**
  - `topicIdFromPath('hub/account/a/b.md')` throws `invalid topic id`: ids have two or three segments.
  - `parseTopicFile` reads `sections:` with items `avatar` and `profile` as `['avatar', 'profile']`, and `[]` when absent.
  - `buildCatalogue` errors: `hub.account.phone: no page topic hub.account`; `hub.account: sections does not list phone`; `hub.account: sections lists unknown topic fax`.
  - `docsPages` returns sections in the order of `sections`, not alphabetical.
- [ ] **Step 2: Run them and see them fail**

Run: `clients/app/scripts/vitest.sh run clients/packages/guide`

- [ ] **Step 3: Implement**
- [ ] **Step 4: Add `sections:` to the Account page** with all 20 child topics, in the order they appear on screen from top to bottom.
- [ ] **Step 5: Run tests and the build**

Run: `pnpm -C clients --filter @voxire/guide build`
Expected: exit 0, no warnings, and `docs.json` has 1 page with 20 sections.

- [ ] **Step 6: Prove the portal does not ship it.** Build the portal and check that no file under `dist` contains the text `"sections":[{"anchor"`.
- [ ] **Step 7: Commit**

### Task 2: Language-aware content in the docs site

**Files:**

- Modify: `clients/web/docs/lib/content.ts`, `clients/web/docs/package.json`, `clients/app/vitest.config.ts`
- Create: `clients/web/docs/lib/languages.ts`, `clients/web/docs/lib/guide.ts`
- Test: `clients/web/docs/lib/content.test.ts`, `clients/web/docs/lib/guide.test.ts`

**Interfaces:**

- Produces:

```ts
// languages.ts
export const DOC_LANGUAGES = ['en', 'fr', 'ar'] as const;
export type DocLanguage = (typeof DOC_LANGUAGES)[number];
export const directionOf = (language: DocLanguage): 'ltr' | 'rtl';
export function localPath(language: DocLanguage, path: string): string; // ('ar', '/guide/') -> '/ar/guide/', en unchanged

// guide.ts
export function getGuidePages(): GuideDocsPage[];
export function getGuidePage(slug: string[]): GuideDocsPage | undefined; // ['hub', 'account']

// content.ts
export function slugifyHeading(value: string): string;
export function getSearchEntries(language: DocLanguage): SearchEntry[];
```

- `guide.ts` reads `../../packages/guide/src/generated/docs.json` from `process.cwd()` with `fs`, as `content.ts` already does for its own pages. A missing file throws an error naming `pnpm --filter @voxire/guide build`.
- `docs:build`, `docs:dev` and `typecheck` run the guide build first.
- The docs site has no tests today: add it as a third project in `clients/app/vitest.config.ts`, rooted at `../web/docs`, including `lib/**/*.test.ts`.

- [ ] **Step 1: Write failing tests**
  - `slugifyHeading('Shipping Zones & Methods')` is still `shipping-zones-methods`.
  - `slugifyHeading('سجل تسجيل الدخول')` is `سجل-تسجيل-الدخول`; `slugifyHeading('Sécurité')` is `sécurité`.
  - The table of contents gives two equal headings the ids `notes` and `notes-2`, and the rendered headings match.
  - `localPath('en', '/faq/')` is `/faq/`; `localPath('fr', '/guide/hub/account/')` is `/fr/guide/hub/account/`.
  - `getSearchEntries('ar')` holds only guide pages and sections with Arabic titles; `getSearchEntries('en')` also holds the 16 existing pages.
- [ ] **Step 2: Run them and see them fail**
- [ ] **Step 3: Implement.** Move the heading renderer out of `docs-page.tsx`, so the ids in the page and in its table of contents come from one function.
- [ ] **Step 4: Run them and see them pass**
- [ ] **Step 5: Commit**

### Task 3: French and Arabic site frame

**Files:**

- Delete: `clients/web/docs/app/layout.tsx`. Move `app/page.tsx` and `app/[...slug]/page.tsx` into `app/(en)/`
- Create: `app/(en)/layout.tsx`, `app/fr/layout.tsx`, `app/ar/layout.tsx`, `components/root-document.tsx`, `components/language-switcher.tsx`, `lib/strings.ts`
- Create: `app/fr/page.tsx`, `app/ar/page.tsx`
- Modify: `components/site-header.tsx`, `site-footer.tsx`, `docs-page.tsx`, `navigation-data.ts`, `app/globals.css`

**Interfaces:**

- Produces: `RootDocument({ language, children })`, which renders `<html lang dir>`, the header, the footer and the search entries for that language.
- Produces: `strings(language)`, one typed object per language, so a missing translation fails the typecheck.

Three root layouts are needed because a static export cannot set `lang` per request.

- French and Arabic navigation lists guide pages, then one group titled "Documentation (English)" in the reader's language, linking to the existing pages.
- The home page of `/fr` and `/ar` is the guide index from Task 4, not a translation of the English home page.
- The language switcher keeps the same guide page and drops to that language's home when the page exists only in English.
- Replace `left`, `right`, `padding-left`, `border-left`, `margin-left` and `text-align: left` in `globals.css` with logical properties. Mirror arrow characters in Arabic.

- [ ] **Step 1: Write the strings in all three languages** and run both copy review skills on them.
- [ ] **Step 2: Implement the layouts, switcher and CSS**
- [ ] **Step 3: Build and check the static output**

Run: `pnpm -C clients/web/docs docs:build`
Expected: `out/ar/index.html` contains `<html lang="ar" dir="rtl"`, `out/fr/index.html` contains `<html lang="fr" dir="ltr"`, `out/404.html` exists, and every one of the 16 old addresses still has its `index.html`.

- [ ] **Step 4: Commit**

### Task 4: Guide pages

**Files:**

- Create: `clients/web/docs/components/guide-page.tsx`, `components/guide-index.tsx`
- Create: `app/(en)/guide/page.tsx`, `app/(en)/guide/[...slug]/page.tsx`, and the same `guide/[...slug]/page.tsx` under `app/fr` and `app/ar`
- Test: `clients/web/docs/lib/guide.test.ts`

**Interfaces:**

- Consumes: `getGuidePages`, `getGuidePage`, `localPath`, `strings`.
- Produces: `guidePageHtml(page: GuideDocsPage, language: DocLanguage): string` in `lib/guide.ts`.

A page is: the title as the only `h1`, the summary, the body, the text after the body's first second-level heading, then one section per child topic with `<h2 id="{anchor}">`. Headings inside a child topic move down one level so none is skipped. Page metadata includes `alternates.languages` for the three addresses.

- [ ] **Step 1: Write failing tests**
  - The Account page in each language has exactly one `h1`, and `id="login-history"` appears exactly once.
  - Sections follow the `sections` order.
  - A child topic whose text contains `## Notes` renders it as `h3`.
- [ ] **Step 2: Run them and see them fail**
- [ ] **Step 3: Implement**, with `scroll-margin-top` on section headings so the sticky header does not cover them.
- [ ] **Step 4: Check in a real browser** at 390 and 1280px, in all three languages, against the built `out/` folder: no sideways scroll; `#login-history` lands with its heading fully visible below the header; the table of contents and search work; the language switcher stays on the page. Save screenshots of Arabic at 390px and English at both sizes.
- [ ] **Step 5: Commit. PR A is ready.**

### Task 5: "Read more" in the pop-up

**Files:**

- Create: `clients/packages/guide/src/docsUrl.ts`
- Modify: `clients/packages/guide/src/GuideMarker.tsx`, `clients/app/src/locales/{en,fr,ar}/guide.json`
- Test: `clients/packages/guide/src/docsUrl.test.ts`, `GuideMarker.test.tsx`

**Interfaces:**

- Produces: `guideDocsUrl(topic: string, language: string): string`

- [ ] **Step 1: Write failing tests**
  - `guideDocsUrl('hub.account', 'en')` is `https://docs.rtylr.com/guide/hub/account/`
  - `guideDocsUrl('hub.account.phone', 'ar')` is `https://docs.rtylr.com/ar/guide/hub/account/#phone`
  - `'fr-CA'` gives the `/fr/` address; `'de'` gives the English one.
  - The open pop-up has a link named "Read more" with that address, `target="_blank"` and `rel="noopener noreferrer"`. Its accessible name says it opens in a new tab.
  - Following the link does not dismiss the marker.
- [ ] **Step 2: Run them and see them fail**
- [ ] **Step 3: Implement.** The link sits between the text and "Got it" and is at least 44px high. Add `popup.readMore` and `popup.readMoreLabel` in all three languages.
- [ ] **Step 4: Run them and see them pass**
- [ ] **Step 5: Commit**

### Task 6: Help button only where it helps, Settings included

**Files:**

- Create: `clients/packages/guide/src/GuideRegion.tsx`
- Modify: `clients/packages/guide/src/GuideMarker.tsx`, `index.ts`
- Modify: `clients/app/src/shell/GuideHelpButton.tsx`, `PortalShell.tsx`, `clients/app/src/features/settings/SettingsModal.tsx`, `settingsModal.css`
- Test: `clients/packages/guide/src/GuideRegion.test.tsx`, `clients/app/src/shell/GuideHelpButton.test.tsx`, the Settings window's test

**Interfaces:**

- Produces:

```ts
export function GuideRegion(props: { children: ReactNode }): JSX.Element;
/** True while at least one marker is mounted in the nearest region, dismissed ones included. */
export function useRegionHasMarkers(): boolean;
```

One region wraps the portal page and its top bar, another wraps the Settings window, so a marker in Settings does not switch on the button behind it. A marker registers with its nearest region while the guide is on, whether or not it is dismissed.

- [ ] **Step 1: Write failing tests**
  - No markers: the Help button is absent. One marker: present. That marker dismissed: still present. Marker unmounted: absent.
  - A marker inside a nested region does not count for the outer one.
  - Settings, Account shows a Help button; pressing it brings back a dismissed marker; Settings on a section without markers shows no button.
  - The guide switched off in settings: no Help button anywhere.
- [ ] **Step 2: Run them and see them fail**
- [ ] **Step 3: Implement.** In Settings the button sits beside the window's title and does not overlap its Close button at 390px.
- [ ] **Step 4: Run them and see them pass**
- [ ] **Step 5: Commit**

### Task 7: Check the whole path in a browser

**Files:**

- Create: `clients/app/e2e/mobile/guide.mobile.spec.ts`

- [ ] **Step 1: Write the test**, in English and Arabic at phone size with the existing `stubMobileSession`: open Settings, Account; tap the Login history marker; the "Read more" link has the address from Task 5; "Got it" hides the marker; the Help button brings it back.
- [ ] **Step 2: Run it**, and the existing Home and Account phone tests.
- [ ] **Step 3: Check every link the portal can produce** against the live docs site after PR A: all 21 topics in three languages answer 200, and each anchor exists in the page.
- [ ] **Step 4: Run the full portal suite, typechecks and lint. Take screenshots** at 390px in English and Arabic, and at 1280px.
- [ ] **Step 5: Commit. PR B is ready.**
