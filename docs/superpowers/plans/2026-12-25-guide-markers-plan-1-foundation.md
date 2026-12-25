# Guide Markers, Plan 1: Foundation and First Screen Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Ship the question-mark guide marker in the portal with per-person preferences saved on the server, and one fully covered screen (Settings, Account) in English, French and Arabic for sign-off.

**Architecture:** A new shared package, `@voxire/guide`, owns topic content as Markdown files, a build step that validates them and emits per-language, per-module JSON plus a TypeScript union of topic ids, and the marker and provider components. The portal supplies state to the provider from a new `hub/portal/v1` guide preferences endpoint, stored as a JSON column on the existing `portal_preferences` row.

**Tech Stack:** React 19, TypeScript, Vite, Vitest, TanStack Query, Radix Popover and Dialog through `@voxire/ui`, `react-markdown`, TypeSpec with `onkt`, Rust (axum, sqlx, MySQL).

**Spec:** `docs/superpowers/specs/2026-12-25-in-app-guide-markers-design.md`

**This is plan 1 of 4 for phase 1.** Not in this plan: the docs site languages and the "Read more" link (plan 2), the Help Center (plan 3), the remaining core hub content (plan 4). The pop-up ships without "Read more" until plan 2 gives it somewhere to go.

## Global Constraints

- Work in the worktree `/Users/abedamouneh/Development/rtylr-guide-markers` on branch `feat/in-app-guide-markers`. Read `AGENTS.md` first.
- Package manager is pnpm, run as `pnpm -C clients ...`. Never npm or yarn.
- `cargo` is not on PATH. Use `~/.rustup/toolchains/stable-aarch64-apple-darwin/bin/cargo`, run from `services/onion`.
- `voxie/gen/` is generated and gitignored. Regenerate with `make -C voxie generate`. Never edit or commit it.
- Every user-facing string goes through the locale system, in `en`, `fr` and `ar` together. Translation keys are root-qualified: `t('guide.popup.gotIt')` reads `popup.gotIt` from `guide.json`.
- French and Arabic copy is checked with the `french-copy-review` and `arabic-copy-review` skills before it is committed.
- Mobile first: `min-width` only, works at 390px, touch targets at least 44 by 44 pixels, logical properties (`ms-`, `me-`, `ps-`, `pe-`, `start`, `end`) for right-to-left.
- No hardcoded colours. Use existing theme tokens and CSS custom properties.
- No `any`, no `@ts-ignore`, no unsafe casts, no `console.log`, no commented-out code.
- No em dashes anywhere: code comments, copy, content, commit messages.
- Summary line of a topic: at most 140 characters.
- A marker is never rendered inside another interactive element.
- Markers are not placed on Save, Cancel or Close buttons, navigation or menu items, or icon-only toolbar buttons. Those are explained in their section's topic.
- Commits: one per file or logical unit, short imperative subject, no `feat:` style prefixes, no `Co-Authored-By`. Commit after each task without asking. Do not push until asked.
- New dependencies: none beyond `react-markdown`, which the workspace already uses (`clients/packages/caret/package.json`); pin the same version.

## Review Focus

1. A preference save fails (offline or a 500): the change on screen is reverted and the person sees an error toast. Owned by Task 9.
2. Two devices dismiss different markers: both stay dismissed, because saves are add and remove operations and not whole lists. Owned by Task 2.
3. A topic's text cannot be loaded, or is missing in the current language at runtime: the marker renders nothing and the page still works. Owned by Task 8.
4. A dismissed id refers to a topic that no longer exists: it is ignored on screen and can still be restored on the server. Owned by Tasks 2 and 8.
5. A content file is malformed (no front matter, missing in one language, summary over 140 characters): the build fails and names the file. Owned by Task 5.

---

## File Structure

```
voxie/api/hub/portal/v1/models.tsp            modify: guide preference models
voxie/api/hub/portal/v1/service.tsp           modify: PortalGuideService
services/onion/contexts/portal/src/guide.rs   create: rules for guide preferences, with tests
services/onion/contexts/portal/src/guide_api.rs  create: routes and wire mapping
services/onion/contexts/portal/src/infrastructure.rs  modify: GuideStore on the same repository
services/onion/contexts/portal/src/lib.rs     modify: export the two modules
services/onion/apps/api/src/main.rs           modify: mount the guide router
services/onion/internal/modules/portal/sql/migration_20261225_portal_guide_preferences.sql  create
services/onion/internal/platform/database/schema_registry.tsv  modify: register the migration

clients/packages/guide/
  package.json, tsconfig.json, tsconfig.test.json   create, modelled on clients/packages/consent
  content/<lang>/<module>/<page>/index.md           page topic
  content/<lang>/<module>/<page>/<name>.md          field, section or action topic
  scripts/build.ts            reads content, writes src/generated
  scripts/changed-sources.ts  lists topics whose sources changed
  src/catalogue/frontmatter.ts   parse one content file
  src/catalogue/topicId.ts       path to id and back
  src/catalogue/catalogue.ts     validate a whole content tree
  src/catalogue/changed.ts       match changed files to topics
  src/generated/                 gitignored output
  src/types.ts, src/loadGuide.ts, src/GuideProvider.tsx, src/GuideMarker.tsx, src/index.ts

clients/packages/ui/src/components/Tooltip.tsx   create: moved from the portal
clients/app/src/shared/components/ui/tooltip.tsx modify: re-export from @voxire/ui
clients/app/scripts/ensure-guide.sh              create: build guide output when missing
clients/app/src/shell/guidePreferences.ts        create: query and mutation hooks
clients/app/src/shell/PortalGuide.tsx            create: provider wiring and reveal state
clients/app/src/shell/GuideHelpButton.tsx        create: top bar button
clients/app/src/shell/GuideIntroNote.tsx         create: one-time note
clients/app/src/features/settings/Settings/components/Account/GuideSettings.tsx  create
clients/app/src/locales/{en,fr,ar}/guide.json    create: interface strings
```

Topic id rule: the path under `content/<lang>/` with `/` replaced by `.`, `.md` removed, and a trailing `index` dropped. `content/en/hub/account/full-name.md` is `hub.account.full-name`; `content/en/hub/account/index.md` is `hub.account`. The first segment is the module.

---

### Task 1: Guide preferences contract

**Files:**

- Modify: `voxie/api/hub/portal/v1/models.tsp`
- Modify: `voxie/api/hub/portal/v1/service.tsp`

**Interfaces:**

- Produces, on the wire:

```typespec
model GuidePreferences {
  enabled: boolean;
  dismissed: string[];
  intro_seen: boolean;
}
model GetGuidePreferencesRequest {}
model GetGuidePreferencesResponse { guide: GuidePreferences; }
model SaveGuidePreferencesRequest {
  enabled?: boolean;
  /** Topic ids to add to the dismissed list. */
  dismiss?: string[];
  /** Topic ids to remove from the dismissed list. */
  restore?: string[];
  /** Clears the dismissed list before dismiss is applied. */
  restore_all?: boolean;
  intro_seen?: boolean;
}
model SaveGuidePreferencesResponse { guide: GuidePreferences; }

@route("/")
interface PortalGuideService {
  @get @route("/portal/guide")
  getGuidePreferences(...GetGuidePreferencesRequest): GetGuidePreferencesResponse;
  @put @route("/portal/guide")
  saveGuidePreferences(...SaveGuidePreferencesRequest): SaveGuidePreferencesResponse;
}
```

- Produces, generated: Rust types under `voxie_contracts::contracts::hub::portal::v1::types`, and a TypeScript client exported from `@voxire/voxie/hub/portal/v1/client`. Confirm the generated client's export name after generating; later tasks call it `PortalGuideServiceClient`.

- [ ] **Step 1:** Add the models and the interface above, each with a doc comment in the style of the neighbouring ones.
- [ ] **Step 2:** Run `make -C voxie generate`. Expected: exits 0, and `grep -r "GuidePreferences" voxie/gen/rust/hub/portal/v1 voxie/gen/ts | head` shows both outputs.
- [ ] **Step 3:** Run `pnpm -C clients --filter @voxire/voxie typecheck`. Expected: exits 0.
- [ ] **Step 4:** Commit `models.tsp` and `service.tsp` separately: "Add guide preference models to the portal contract", "Add the portal guide service".

### Task 2: Guide preference rules (Rust)

**Files:**

- Create: `services/onion/contexts/portal/src/guide.rs`
- Modify: `services/onion/contexts/portal/src/lib.rs`

**Interfaces:**

- Produces:

```rust
pub const MAX_TOPIC_ID_LEN: usize = 120;
pub const MAX_DISMISSED: usize = 5000;

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Guide { pub enabled: bool, pub dismissed: Vec<String>, pub intro_seen: bool }
impl Default for Guide  // enabled: true, dismissed: [], intro_seen: false

#[derive(Clone, Debug, Default)]
pub struct GuideChange {
    pub enabled: Option<bool>,
    pub dismiss: Vec<String>,
    pub restore: Vec<String>,
    pub restore_all: bool,
    pub intro_seen: Option<bool>,
}

pub fn valid_topic_id(id: &str) -> bool;
pub fn apply(current: Guide, change: GuideChange) -> Result<Guide, String>;
pub fn decode(raw: Option<&str>) -> Result<Guide, String>;
```

Rules: a valid id is at most 120 characters and has two or more dot-separated segments, each lowercase letters and digits with single hyphens between them (`hub.account.full-name`). `apply` order is `restore_all`, then `restore`, then `dismiss`; `dismissed` stays sorted and free of duplicates; an invalid id in `dismiss` is an error naming the id; an unknown id in `restore` is not an error; more than 5000 entries after applying is an error. `decode(None)` and `decode(Some("null"))` return the default. `Guide` deserializes with `#[serde(default)]` so a stored object missing a field still decodes.

- [ ] **Step 1: Write the failing tests** in a `#[cfg(test)] mod tests` at the bottom of `guide.rs`:

```rust
#[test] fn default_is_on_with_nothing_dismissed()   // Guide::default() == Guide { enabled: true, dismissed: vec![], intro_seen: false }
#[test] fn decode_none_and_null_give_default()
#[test] fn decode_fills_missing_fields()             // decode(Some(r#"{"enabled":false}"#)) keeps dismissed empty, intro_seen false
#[test] fn dismiss_adds_sorted_without_duplicates()  // dismiss ["hub.b","hub.a","hub.a"] -> ["hub.a","hub.b"]
#[test] fn two_devices_dismissing_different_topics_keep_both()
        // apply(apply(default, dismiss ["hub.a"]), dismiss ["hub.b"]).dismissed == ["hub.a","hub.b"]
#[test] fn restore_removes_and_ignores_unknown()
#[test] fn restore_all_then_dismiss_in_one_change() // restore_all + dismiss ["hub.c"] on ["hub.a"] -> ["hub.c"]
#[test] fn invalid_id_is_rejected()                 // "Hub.A", "hub", "hub..a", "hub.a_b", 121 chars: each Err containing the id
#[test] fn over_limit_is_rejected()                 // 5001 distinct ids -> Err
#[test] fn enabled_and_intro_seen_only_change_when_sent()
```

- [ ] **Step 2:** Add `pub mod guide;` to `lib.rs`. Run `~/.rustup/toolchains/stable-aarch64-apple-darwin/bin/cargo test -p onion-portal guide`. Expected: fails to compile, functions not defined.
- [ ] **Step 3:** Implement the items in the Interfaces block.
- [ ] **Step 4:** Run the same command. Expected: 10 passed.
- [ ] **Step 5:** Commit "Add the rules for guide preferences".

### Task 3: Store and serve guide preferences

**Files:**

- Create: `services/onion/internal/modules/portal/sql/migration_20261225_portal_guide_preferences.sql`
- Modify: `services/onion/internal/platform/database/schema_registry.tsv`
- Modify: `services/onion/contexts/portal/src/infrastructure.rs`
- Create: `services/onion/contexts/portal/src/guide_api.rs`
- Modify: `services/onion/contexts/portal/src/lib.rs`
- Modify: `services/onion/apps/api/src/main.rs` (near line 352, where `portal_router` is built)

**Interfaces:**

- Consumes: `guide::{Guide, GuideChange, apply, decode}` from Task 2; the generated request and response types from Task 1.
- Produces:

```rust
// guide.rs
#[async_trait] pub trait GuideStore: Send + Sync {
    async fn guide(&self, user_id: i64) -> Result<Guide, String>;
    async fn change_guide(&self, user_id: i64, change: GuideChange) -> Result<Guide, String>;
}
// guide_api.rs
pub fn router(store: Arc<dyn GuideStore>) -> Router;   // GET and PUT /portal/guide
pub(crate) fn change_from_request(request: &SaveGuidePreferencesRequest) -> GuideChange;
pub(crate) fn to_wire(guide: &Guide) -> GuidePreferences;
```

Migration, one statement: `ALTER TABLE portal_preferences ADD COLUMN guide json NULL;`. Register it in `schema_registry.tsv` following the two `migration_20261224_*` lines at the end of the file.

`SqlxPortalRepository` implements `GuideStore`. `change_guide` follows `update_layout` exactly: `INSERT IGNORE` the row, open a transaction, `SELECT CAST(guide AS CHAR) ... FOR UPDATE`, `decode`, `apply`, `UPDATE`, commit. An `apply` error becomes HTTP 400 with the message; a signed-out caller gets 403 the same way `signed_in` does in `api.rs`. Reuse `read_body`, `decode_json` and `signed_in` from `api.rs` by making them `pub(crate)`.

- [ ] **Step 1: Write the failing tests** in `guide_api.rs`:

```rust
#[test] fn request_with_only_enabled_changes_nothing_else()
        // {"enabled":false} -> GuideChange { enabled: Some(false), dismiss: [], restore: [], restore_all: false, intro_seen: None }
#[test] fn request_carries_dismiss_restore_and_restore_all()
#[test] fn wire_shape_matches_stored_guide()   // to_wire keeps enabled, dismissed order and intro_seen
```

- [ ] **Step 2:** Run `cargo test -p onion-portal guide_api`. Expected: fails to compile.
- [ ] **Step 3:** Add the migration and registry line, the `GuideStore` implementation, `guide_api.rs`, and `pub mod guide_api;`.
- [ ] **Step 4:** In `main.rs`, build `onion_portal::guide_api::router(Arc::new(SqlxPortalRepository::new(pool)))` and merge it wherever `portal_router` is merged.
- [ ] **Step 5:** Run `cargo test -p onion-portal` then `cargo clippy -p onion-portal -p onion-api -- -D warnings` (use the API crate's real package name from `apps/api/Cargo.toml`). Expected: all pass, no warnings.
- [ ] **Step 6:** Run `cargo test -p onion-platform schema` or whichever test covers `schema_registry.tsv` (find it with `grep -rn "schema_registry" services/onion --include='*.rs' -l`). Expected: passes. If no such test exists, say so in the task report.
- [ ] **Step 7:** Commit in order: migration, registry line, store, routes, wiring. One commit each.

Not verified by this task: the SQL against a real database. Task 14 exercises it through the running app.

### Task 4: Guide package and content file parsing

**Files:**

- Create: `clients/packages/guide/package.json`, `tsconfig.json`, `tsconfig.test.json` (copy the shape of `clients/packages/consent`; name `@voxire/guide`; peer dependencies `react`, `react-i18next`; dependencies `@voxire/ui`, `react-markdown`)
- Create: `clients/packages/guide/src/catalogue/frontmatter.ts`, `frontmatter.test.ts`
- Create: `clients/packages/guide/src/catalogue/topicId.ts`, `topicId.test.ts`

**Interfaces:**

- Produces:

```ts
export interface ParsedTopicFile {
  title: string;
  summary: string;
  sources: string[]; // repo-relative paths; may be empty outside English
  body: string; // Markdown before the first "## " heading, trimmed
  more: string; // Markdown from the first "## " heading on, or ""
}
export function parseTopicFile(text: string): ParsedTopicFile; // throws Error with a reason
export function topicIdFromPath(relativePath: string): string; // "hub/account/index.md" -> "hub.account"
export function moduleOfTopic(id: string): string; // "hub.account.full-name" -> "hub"
```

File format, parsed by hand (no YAML library):

```
---
title: Full name
summary: The name teammates see across rtylr.
sources:
  - clients/app/src/features/settings/Settings/components/Account/Account.tsx
---
Body Markdown.

## More detail
Only shown on the docs page.
```

- [ ] **Step 1: Write the failing tests**

```ts
// frontmatter.test.ts
it(
  "reads title, summary, sources and splits body at the first second-level heading",
);
it("returns empty more when there is no second-level heading");
it("returns empty sources when the key is absent");
it('throws "missing front matter" when the file does not start with ---');
it('throws "missing title" and "missing summary" when either is empty');
it('throws "empty body" when nothing precedes the first second-level heading');
it("keeps a colon inside a value"); // "summary: Rate: how much per hour." -> "Rate: how much per hour."
// topicId.test.ts
it("maps hub/account/full-name.md to hub.account.full-name");
it("drops a trailing index");
it("rejects a single-segment path and uppercase or underscore segments");
it("returns the first segment as the module");
```

- [ ] **Step 2:** Run `pnpm -C clients install` then `clients/app/scripts/vitest.sh run clients/packages/guide/src/catalogue`. Expected: FAIL, modules not found.
- [ ] **Step 3:** Implement both files. The id rule matches `valid_topic_id` in Task 2.
- [ ] **Step 4:** Run the same vitest command. Expected: 11 passed.
- [ ] **Step 5:** Commit: package scaffold, then `frontmatter`, then `topicId`, each with its test.

### Task 5: Catalogue validation and the build step

**Files:**

- Create: `clients/packages/guide/src/catalogue/catalogue.ts`, `catalogue.test.ts`
- Create: `clients/packages/guide/scripts/build.ts`
- Create: `clients/app/scripts/ensure-guide.sh`
- Modify: `clients/packages/guide/package.json` (script `"build": "node --experimental-strip-types scripts/build.ts"`)
- Modify: `clients/app/package.json` (prefix `dev`, `build`, `typecheck` and `typecheck:all` with `./scripts/ensure-guide.sh &&`)
- Modify: `.gitignore` (add `clients/packages/guide/src/generated/`)

**Interfaces:**

- Consumes: `parseTopicFile`, `topicIdFromPath`, `moduleOfTopic`.
- Produces:

```ts
export const GUIDE_LANGUAGES = ["en", "fr", "ar"] as const;
export type GuideLanguage = (typeof GUIDE_LANGUAGES)[number];
export const SUMMARY_MAX = 140;

export interface CatalogueTopic {
  id: string;
  module: string;
  sources: string[];
  text: Record<
    GuideLanguage,
    { title: string; summary: string; body: string; more: string }
  >;
}
export interface CatalogueResult {
  topics: CatalogueTopic[];
  errors: string[];
  warnings: string[];
}

/** files: path relative to content/, e.g. "en/hub/account/index.md" -> file text.
 *  usedIds: topic ids found in app source. sourceExists: does a repo path exist. */
export function buildCatalogue(
  files: Record<string, string>,
  usedIds: ReadonlySet<string>,
  sourceExists: (path: string) => boolean,
): CatalogueResult;
```

Errors (each message starts with the file path or topic id): parse failure; topic missing in a language; summary longer than 140 characters; English file with no `sources`; a listed source that does not exist. Warnings: a topic no code refers to. `sources` are read from the English file only.

`build.ts` reads `content/`, collects `usedIds` by scanning `clients/app/src` and `clients/pos/src` for `topic="..."` and `guide="..."` string literals in `.tsx` files, calls `buildCatalogue`, prints warnings, exits 1 after printing every error, and otherwise writes:

- `src/generated/<lang>/<module>.json`: `Record<topicId, { title, summary, body }>` (no `more`; plan 2 reads it for docs)
- `src/generated/topics.ts`: `export type GuideTopicId = 'a' | 'b' | ...;` and `export const GUIDE_MODULES = [...] as const;`. With no topics, the type is `never`.

`ensure-guide.sh` runs the build when `src/generated/topics.ts` is missing or older than any file under `content/`, in the style of the existing `ensure-contracts.sh`.

- [ ] **Step 1: Write the failing tests** in `catalogue.test.ts`, using in-memory `files`:

```ts
it(
  "builds one topic from three language files with sources taken from English",
);
it("reports a topic missing in ar, naming the topic id and the language");
it("reports a summary of 141 characters and accepts 140");
it("reports an English file without sources");
it("reports a source path that does not exist");
it("reports a malformed file with its path and the parse reason");
it("warns, without an error, on a topic no code uses");
it("returns every error in one pass, not just the first");
```

- [ ] **Step 2:** Run `clients/app/scripts/vitest.sh run clients/packages/guide/src/catalogue/catalogue.test.ts`. Expected: FAIL.
- [ ] **Step 3:** Implement `buildCatalogue`, then `build.ts`, `ensure-guide.sh`, the script entries and the ignore line.
- [ ] **Step 4:** Run the vitest command. Expected: 8 passed. Run `pnpm -C clients --filter @voxire/guide build` with an empty `content/`. Expected: exits 0 and writes `src/generated/topics.ts` with `GuideTopicId = never`.
- [ ] **Step 5:** Run `pnpm -C clients --filter @rtylr/portal typecheck`. Expected: exits 0, and the guide output is regenerated when deleted first.
- [ ] **Step 6:** Commit: catalogue with test, build script, ensure script, portal script wiring, ignore line.

### Task 6: Flag topics when their screen changes

**Files:**

- Create: `clients/packages/guide/src/catalogue/changed.ts`, `changed.test.ts`
- Create: `clients/packages/guide/scripts/changed-sources.ts`
- Modify: `clients/packages/guide/package.json` (script `"changed": "node --experimental-strip-types scripts/changed-sources.ts"`)
- Modify: `.github/workflows/portal.yml` (job `checks`)

**Interfaces:**

- Consumes: `CatalogueTopic`.
- Produces: `export function topicsToRecheck(topics: CatalogueTopic[], changedFiles: string[]): { id: string; sources: string[] }[];`

A topic needs a second look when a changed file is one of its sources and none of that topic's own content files changed in the same diff. `changed-sources.ts <base-ref>` runs `git diff --name-only <base-ref>...HEAD`, prints one `::warning::` line per topic (id and the changed source), and always exits 0: this is advice to the author, not a gate. The workflow step runs it on pull requests against the base branch, after checkout with enough history for the three-dot diff.

- [ ] **Step 1: Write the failing tests**

```ts
it("lists a topic when one of its sources changed");
it("does not list a topic whose content changed in the same diff"); // any of content/{en,fr,ar}/<path>.md
it("lists nothing when no source changed");
it("lists a topic once when two of its sources changed, with both sources");
```

- [ ] **Step 2:** Run `clients/app/scripts/vitest.sh run clients/packages/guide/src/catalogue/changed.test.ts`. Expected: FAIL.
- [ ] **Step 3:** Implement `changed.ts`, the script and the workflow step.
- [ ] **Step 4:** Run the vitest command. Expected: 4 passed. Run `pnpm -C clients --filter @voxire/guide changed origin/main`. Expected: exits 0 and prints nothing.
- [ ] **Step 5:** Commit: `changed` with test, script, workflow step.

### Task 7: Move the tooltip into the shared UI package

**Files:**

- Create: `clients/packages/ui/src/components/Tooltip.tsx` (moved from `clients/app/src/shared/components/ui/tooltip.tsx`, importing `cn` from `../lib/cn`)
- Modify: `clients/packages/ui/src/index.ts` (export `Tooltip`, `TooltipProps`, `TooltipSide`)
- Modify: `clients/app/src/shared/components/ui/tooltip.tsx` (becomes `export { Tooltip, type TooltipProps, type TooltipSide } from '@voxire/ui';`)

**Interfaces:**

- Produces: `import { Tooltip } from '@voxire/ui'` with the existing props (`children`, `content`, `side`, `disabled`, `focusable`, `className`, `contentClassName`).

- [ ] **Step 1:** Move the file and add the exports. Behaviour is unchanged; this is a move so the guide package can use it.
- [ ] **Step 2:** Run `clients/app/scripts/vitest.sh run clients/app/src/shared/avatar/AvatarNameTooltip.test.tsx`. Expected: PASS, as before the move.
- [ ] **Step 3:** Run `pnpm -C clients --filter @voxire/ui typecheck` and `pnpm -C clients --filter @rtylr/portal typecheck`. Expected: both exit 0.
- [ ] **Step 4:** Commit "Move the tooltip into the shared UI package".

### Task 8: Marker, pop-up and provider

**Files:**

- Create: `clients/packages/guide/src/types.ts`, `loadGuide.ts`, `GuideProvider.tsx`, `GuideMarker.tsx`, `index.ts`
- Test: `clients/packages/guide/src/GuideMarker.test.tsx`, `loadGuide.test.ts`

**Interfaces:**

- Consumes: `GuideTopicId` from `./generated/topics`; `Tooltip`, `Popover`, `PopoverTrigger`, `PopoverContent`, `Dialog`, `DialogContent`, `DialogTitle` from `@voxire/ui`.
- Produces:

```ts
export interface GuideTopic {
  title: string;
  summary: string;
  body: string;
}
export type GuideModuleText = Record<string, GuideTopic>;
export type GuideLoader = (
  language: string,
  module: string,
) => Promise<GuideModuleText>;

/** Default loader over ./generated/<lang>/<module>.json via a lazy import.meta.glob.
 *  Falls back to English when the language has no file. Resolves {} when the module has none. */
export const loadGuideModule: GuideLoader;

export interface GuideContextValue {
  enabled: boolean;
  dismissed: ReadonlySet<string>;
  revealAll: boolean; // header Help button is on
  language: string;
  dismiss(id: string): void;
  restore(id: string): void;
  load?: GuideLoader; // tests inject; defaults to loadGuideModule
}
export function GuideProvider(props: {
  value: GuideContextValue;
  children: React.ReactNode;
}): JSX.Element;
export function useGuide(): GuideContextValue | null;

export function GuideMarker(props: {
  topic: GuideTopicId;
  className?: string;
}): JSX.Element | null;
```

Behaviour of `GuideMarker`:

- Renders nothing when there is no provider, when `enabled` is false, when the topic is dismissed and `revealAll` is false, while its text is loading, or when the loaded module has no entry for the id.
- Otherwise a `<button type="button">` with `aria-label={t('guide.marker.label', { title })}`, the lucide `CircleHelp` icon at 16px, and a 44 by 44 pixel hit area that does not change the row height (negative margin or an absolutely positioned `::before`).
- Hover or focus shows `summary` in `Tooltip`. Click, Enter or Space opens the pop-up; the tooltip is disabled while it is open.
- Pop-up: `Popover` when `matchMedia('(min-width: 640px)')` matches, otherwise `Dialog` as a bottom sheet. Content: the title as a heading, `body` through `react-markdown`, and one action button: `t('guide.popup.gotIt')` calling `dismiss(topic)` and closing, or, when the topic is already dismissed (seen through `revealAll`), `t('guide.popup.showAgain')` calling `restore(topic)`.
- Escape closes and returns focus to the marker (Radix default; assert it).
- Module text is cached per `language/module` in a module-level `Map` of promises, so twenty markers on a page make one request.

- [ ] **Step 1: Write the failing tests** (render inside `GuideProvider` with an injected `load` that returns `{ 'hub.account.full-name': { title: 'Full name', summary: 'The name teammates see.', body: 'Shown on **tasks**.' } }`, and real `guide.json` English strings):

```ts
// GuideMarker.test.tsx
it('renders a button named "Help: Full name" once text has loaded');
it("renders nothing when the guide is turned off");
it(
  "renders nothing for a dismissed topic, and renders it when revealAll is true",
);
it("renders nothing when the loader rejects"); // Review Focus 3
it("renders nothing when the module has no entry for the topic"); // Review Focus 3 and 4
it("opens the pop-up on click with the title and the body as formatted text");
it('calls dismiss with the topic id and closes when "Got it" is pressed');
it(
  'offers "Show this again" and calls restore for a dismissed topic under revealAll',
);
it("closes on Escape and returns focus to the marker");
it("calls the loader once for two markers in the same module");
// loadGuide.test.ts
it("resolves an empty object for a module with no generated file");
```

- [ ] **Step 2:** Run `clients/app/scripts/vitest.sh run clients/packages/guide/src/GuideMarker.test.tsx clients/packages/guide/src/loadGuide.test.ts`. Expected: FAIL.
- [ ] **Step 3:** Implement the five files. `index.ts` exports everything in the Interfaces block plus `GuideTopicId`.
- [ ] **Step 4:** Run the same command. Expected: 11 passed. Run `pnpm -C clients --filter @voxire/guide typecheck` and `typecheck:tests`. Expected: exit 0.
- [ ] **Step 5:** Commit: types, loader with test, provider, marker with test, index.

### Task 9: Portal interface strings and preference hooks

**Files:**

- Create: `clients/app/src/locales/en/guide.json`, `fr/guide.json`, `ar/guide.json`
- Create: `clients/app/src/shell/guidePreferences.ts`
- Test: `clients/app/src/shell/guidePreferences.test.tsx`
- Modify: `clients/app/package.json` (add `@voxire/guide: workspace:*`)

**Interfaces:**

- Consumes: the generated `PortalGuideServiceClient`; `createOneKitClient` from `@voxire/api`, used exactly as in `clients/app/src/shell/portalLayout.ts`.
- Produces:

```ts
export interface GuidePreferences {
  enabled: boolean;
  dismissed: string[];
  intro_seen: boolean;
}
export const guidePreferencesKey = ["portal-guide"] as const;
export function useGuidePreferences(
  userId: string | number | undefined,
): GuidePreferences | undefined;
export function useSaveGuidePreferences(
  userId: string | number | undefined,
): UseMutationResult<GuidePreferences, unknown, SaveGuidePreferencesRequest>;
/** What the screen should show right after a change, before the server answers. */
export function applyGuideChange(
  current: GuidePreferences,
  change: SaveGuidePreferencesRequest,
): GuidePreferences;
```

`useSaveGuidePreferences` is optimistic in the same shape as `useSavePortalLayout`: `onMutate` writes `applyGuideChange(previous, request)` into the cache, `onError` restores `previous` and calls `toast.error(t('guide.saveFailed'))`, `onSuccess` writes the server's answer. `applyGuideChange` mirrors the server order: `restore_all`, `restore`, `dismiss`.

English strings, exact:

```json
{
  "marker": { "label": "Help: {{title}}" },
  "popup": {
    "gotIt": "Got it",
    "showAgain": "Show this again",
    "close": "Close"
  },
  "help": { "show": "Show help markers", "hide": "Hide help markers" },
  "settings": {
    "title": "Guide markers",
    "description": "Small question marks next to things in rtylr explain what they are and how they work.",
    "enabled": "Show guide markers",
    "restoreAll": "Show all dismissed markers again",
    "restored": "Dismissed markers are showing again."
  },
  "intro": {
    "title": "New: guide markers",
    "body": "Hover over a question mark for a short explanation, or click it for the full one. You can turn them off in your account settings.",
    "openSettings": "Open settings",
    "dismiss": "Got it"
  },
  "saveFailed": "Your guide setting was not saved. Check your connection and try again."
}
```

- [ ] **Step 1: Write the failing tests**

```ts
it("applyGuideChange adds dismissed ids without duplicates");
it(
  "applyGuideChange clears then dismisses when restore_all and dismiss arrive together",
);
it(
  "applyGuideChange leaves enabled and intro_seen alone when they are not sent",
);
it("shows the change at once and keeps the server answer on success");
it(
  "reverts to the previous value and shows the save-failed toast when the request rejects",
); // Review Focus 1
```

- [ ] **Step 2:** Run `clients/app/scripts/vitest.sh run clients/app/src/shell/guidePreferences.test.tsx`. Expected: FAIL.
- [ ] **Step 3:** Write `en/guide.json` as above, then `fr` and `ar` with the same keys. Run both copy-review skills on them. Implement `guidePreferences.ts`.
- [ ] **Step 4:** Run the vitest command. Expected: 5 passed. Run the portal's locale parity test if one covers `src/locales` (find with `grep -rln "parity" clients/app/src --include='*.test.*'`). Expected: PASS.
- [ ] **Step 5:** Commit: dependency line, hooks with test, then `en`, `fr`, `ar` each on its own.

### Task 10: Provider wiring and the header Help button

**Files:**

- Create: `clients/app/src/shell/PortalGuide.tsx`, `clients/app/src/shell/GuideHelpButton.tsx`
- Test: `clients/app/src/shell/PortalGuide.test.tsx`
- Modify: `clients/app/src/shell/PortalShell.tsx` (wrap the shell's children; add the button inside `<header className="portal-topbar">` before `{actions}`, near line 753)

**Interfaces:**

- Consumes: `GuideProvider`, `GuideContextValue`; `useGuidePreferences`, `useSaveGuidePreferences`; `useUserStore`.
- Produces:

```ts
export function PortalGuide(props: { children: React.ReactNode }): JSX.Element;
export function useGuideReveal(): { revealAll: boolean; toggle(): void } | null;
export function GuideHelpButton(): JSX.Element | null;
```

`PortalGuide` builds the context value: `enabled` and `dismissed` from the query (while it is undefined, `enabled` is false so nothing flashes), `language` from `i18n.language`, `dismiss(id)` and `restore(id)` calling the mutation with `{ dismiss: [id] }` and `{ restore: [id] }`. `revealAll` is local state that resets to false when the router's pathname changes. `GuideHelpButton` renders nothing when the guide is turned off; otherwise a `portal-icon-button` with the `CircleHelp` icon, `aria-pressed={revealAll}`, and `aria-label` of `guide.help.hide` when on and `guide.help.show` when off.

The top bar is not rendered on Flow, Caret or Insights. Their Help button is added when their content ships; note this in the PR description.

- [ ] **Step 1: Write the failing tests**

```ts
it("passes enabled false until preferences have loaded");
it("dismiss sends { dismiss: [id] } and restore sends { restore: [id] }");
it(
  "the Help button toggles revealAll and reflects it in aria-pressed and its label",
);
it("revealAll turns off when the route changes");
it("the Help button is not rendered when the guide is turned off");
```

- [ ] **Step 2:** Run `clients/app/scripts/vitest.sh run clients/app/src/shell/PortalGuide.test.tsx`. Expected: FAIL.
- [ ] **Step 3:** Implement both files and the two edits in `PortalShell.tsx`.
- [ ] **Step 4:** Run the vitest command. Expected: 5 passed.
- [ ] **Step 5:** Commit: `PortalGuide` with test, `GuideHelpButton`, shell wiring.

### Task 11: Settings switch

**Files:**

- Create: `clients/app/src/features/settings/Settings/components/Account/GuideSettings.tsx`
- Test: `clients/app/src/features/settings/Settings/components/Account/GuideSettings.test.tsx`
- Modify: `clients/app/src/features/settings/Settings/components/Account/Account.tsx` (render `<GuideSettings />` directly after `<NavigationSettings />`, near line 374)

**Interfaces:**

- Consumes: `useGuidePreferences`, `useSaveGuidePreferences`, `useUserStore`, the `Card` pieces and `Button` from `shared/components/ui`.
- Produces: `export default function GuideSettings(): JSX.Element`

A card titled `guide.settings.title` with `guide.settings.description`, a labelled switch (`role="switch"`, `aria-checked`) for `guide.settings.enabled` that saves `{ enabled }`, and a button `guide.settings.restoreAll` that saves `{ restore_all: true }` and then shows `toast.success(t('guide.settings.restored'))`. The restore button is disabled when nothing is dismissed. Follow `NavigationSettings.tsx` for structure and styling.

- [ ] **Step 1: Write the failing tests**

```ts
it("shows the switch on when preferences say enabled");
it("saves { enabled: false } when the switch is turned off");
it("saves { restore_all: true } and shows the restored message");
it("disables the restore button when nothing is dismissed");
```

- [ ] **Step 2:** Run `clients/app/scripts/vitest.sh run clients/app/src/features/settings/Settings/components/Account/GuideSettings.test.tsx`. Expected: FAIL.
- [ ] **Step 3:** Implement the card and add it to `Account.tsx`.
- [ ] **Step 4:** Run the vitest command plus `Account.test.tsx` in the same folder. Expected: all pass.
- [ ] **Step 5:** Commit: component with test, then the `Account.tsx` line.

### Task 12: One-time note

**Files:**

- Create: `clients/app/src/shell/GuideIntroNote.tsx`
- Test: `clients/app/src/shell/GuideIntroNote.test.tsx`
- Modify: `clients/app/src/shell/PortalShell.tsx` (render once inside `PortalGuide`)

**Interfaces:**

- Consumes: `useGuidePreferences`, `useSaveGuidePreferences`; `settingsModalStore` or the settings route, whichever `PortalShell` already uses to open account settings.
- Produces: `export function GuideIntroNote(): JSX.Element | null`

Shown when preferences have loaded, `enabled` is true and `intro_seen` is false. A small non-blocking notice (`role="status"`), anchored bottom-end, that does not cover the page's primary actions at 390px. Two buttons: `guide.intro.openSettings` opens account settings and saves `{ intro_seen: true }`; `guide.intro.dismiss` saves `{ intro_seen: true }`. It does not render while the first-login tour is active (`Shepherd.activeTour`), and appears after the tour ends.

- [ ] **Step 1: Write the failing tests**

```ts
it("renders the title and body when intro_seen is false");
it(
  "renders nothing when intro_seen is true, when the guide is off, or before preferences load",
);
it("saves { intro_seen: true } when dismissed");
it("opens account settings and saves { intro_seen: true }");
```

- [ ] **Step 2:** Run `clients/app/scripts/vitest.sh run clients/app/src/shell/GuideIntroNote.test.tsx`. Expected: FAIL.
- [ ] **Step 3:** Implement and mount it.
- [ ] **Step 4:** Run the vitest command. Expected: 4 passed.
- [ ] **Step 5:** Commit: note with test, then the shell line.

### Task 13: First screen content, Settings then Account

**Files:**

- Create: `clients/packages/guide/content/{en,fr,ar}/hub/account/*.md`
- Modify: `clients/app/src/shared/components/ui/label.tsx` (optional `guide?: GuideTopicId` prop that renders `<GuideMarker topic={guide} />` after the label text, outside the `<label>` element's click target)
- Test: `clients/app/src/shared/components/ui/label.test.ts` (extend)
- Modify: `clients/app/src/features/settings/Settings/components/Account/Account.tsx`, `NavigationSettings.tsx`, `GuideSettings.tsx`, and `EmployeeContactSettings` (find its file from the import in `Account.tsx`)

**Interfaces:**

- Consumes: `GuideMarker`, `GuideTopicId`; the content format from Task 4.
- Produces: topics `hub.account` (the page) and one per section, per field, and per action button on the Account screen, excluding Save, Cancel and Close.

- [ ] **Step 1:** Read the Account screen and its child components in full. List every section, field and action button. That list, minus the exclusions in Global Constraints, is the topic list. Record it in the task report.
- [ ] **Step 2:** Write the failing label test: `it('renders a help marker beside the label when guide is set, and none when it is not')`. Run it. Expected: FAIL.
- [ ] **Step 3:** Add the `guide` prop to `Label`. Run the test. Expected: PASS.
- [ ] **Step 4:** Write each topic's English file. Each explanation states only what the code does: read the handler and the API call behind each control before describing it. `sources` lists the component file or files it describes. Then write the French and Arabic files.
- [ ] **Step 5:** Run `pnpm -C clients --filter @voxire/guide build`. Expected: exits 0 with no errors. Warnings list any topic not yet placed.
- [ ] **Step 6:** Place the markers: `guide="..."` on labels, `<GuideMarker topic="..." />` beside section titles and action buttons, and `hub.account` beside the page title. Re-run the build. Expected: no warnings.
- [ ] **Step 7:** Dispatch a fresh reviewer subagent with: the topic files, the component files, and the instruction to check every claim in every topic against the code and to review the French and Arabic with the `french-copy-review` and `arabic-copy-review` skills. It reports findings; it does not edit. Resolve every finding.
- [ ] **Step 8:** Run `pnpm -C clients --filter @rtylr/portal typecheck` and `clients/app/scripts/vitest.sh run clients/app/src/features/settings`. Expected: both pass.
- [ ] **Step 9:** Commit: `Label` with test; content one commit per language; marker placement one commit per component file.

### Task 14: Whole-change verification and sign-off material

**Files:** none created; fixes go to the file that owns the defect, each in its own commit.

- [ ] **Step 1:** Run `pnpm -C clients/app test`, `pnpm -C clients -r --filter @rtylr/portal typecheck:all`, `pnpm -C clients -r --filter './packages/*' typecheck`, `pnpm -C clients/app contracts:enforce`, and `cargo test -p onion-portal`. Expected: all pass. Report anything that fails on `origin/main` too as a baseline failure, with evidence.
- [ ] **Step 2:** Run the backend and portal locally against the local database (never production: confirm the API URL the dev server uses before signing in). Apply the migration with `services/onion/scripts/migrate.sh`.
- [ ] **Step 3:** In a real browser, on Settings then Account, check and screenshot each of these at 390px and at desktop width, in English and in Arabic:
  - markers visible, none overlapping or widening the form;
  - hover summary (desktop) and the pop-up, inside the viewport, mirrored correctly in Arabic;
  - "Got it" hides one marker and it stays hidden after a reload;
  - the header Help button brings it back with "Show this again";
  - the settings switch hides every marker and the Help button, and survives a reload;
  - the one-time note appears once and never again after dismissal;
  - keyboard only: Tab reaches a marker, Enter opens it, Escape closes and focus returns.
- [ ] **Step 4:** With the browser offline, press "Got it". Expected: the marker returns and the save-failed toast shows.
- [ ] **Step 5:** Fix what the checks found, re-run the affected check, and commit each fix on its own.
- [ ] **Step 6:** Report: what ran, what passed, what was not checked. Do not push or open a pull request until asked. When asked, embed the screenshots by commit SHA and turn on Auto-fix for the pull request.
