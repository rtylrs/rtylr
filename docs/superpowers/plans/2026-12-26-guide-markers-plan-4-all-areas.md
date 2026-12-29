# Guide Markers, Plan 4: Every Area of the Portal

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Question marks with checked explanations in English, French and Arabic on every area of the portal, prepared out of sight and switched on together.

**Architecture:** Each area is written, checked, and merged while hidden behind one feature flag, `app.guide.allAreas`. A list of released pages in the guide package keeps Account visible as today and keeps unreleased pages off the docs site. On release day the docs pages go live first, then the flag is turned on for everyone. Turning the flag off hides the new areas again without a deploy.

**Tech Stack:** `@voxire/guide` (Markdown topics), React 19, Vitest, Playwright, the server feature flags in `services/onion`.

**Spec:** `docs/superpowers/specs/2026-12-25-in-app-guide-markers-design.md`

## Start here

This section is for an agent that has not seen the earlier work.

**State on 2026-12-26.** The guide is live on one screen, Settings then Account, with 21 topics. That covers the marker, the pop-up, "Got it", the Help button, the settings switch, the saved preferences, and the help pages on docs.rtylr.com in three languages. This plan has been written and nothing in it is built. On 2026-12-28 Abed gave the build to Codex through the board. Start at Task 1: no code exists yet. If your tool does not have the skills named at the top, follow the steps as written: one builder per task, then a separate reviewer who did not write it.

**Where to work.** Repository `rtylrs/rtylr`. On Abed's computer the worktree `/Users/abedamouneh/Development/rtylr-guide-markers`, branch `feat/guide-all-areas`, holds this plan. The branch is local and has not been pushed. It was brought up to `origin/main` on 2026-12-28 with packages installed and contracts generated. If main has moved, merge it in first. Do not work in `/Users/abedamouneh/Development/rtylr`: other sessions use it. After any merge from main run `pnpm -C clients install --frozen-lockfile` and `make -C voxie generate`.

**Read, in this order:** `AGENTS.md`, the spec named above, this plan, then these files.

| To learn                                 | Read                                                                                                                  |
| ---------------------------------------- | --------------------------------------------------------------------------------------------------------------------- |
| What a topic looks like                  | `clients/packages/guide/content/en/hub/account/index.md` and `login-history.md`, then their `fr` and `ar`             |
| How topics are checked and generated     | `clients/packages/guide/src/catalogue/catalogue.ts`, `clients/packages/guide/node/build.ts`                           |
| How a marker is placed                   | `clients/app/src/features/settings/Settings/components/Account/` and `clients/app/src/shared/components/ui/label.tsx` |
| How the app passes a person's choices in | `clients/app/src/shell/PortalGuide.tsx`                                                                               |
| How a browser check is set up            | `clients/app/e2e/mobile/guide.mobile.spec.ts`, `clients/app/e2e/mobile/support/session.ts`                            |

**A topic file.** The path gives the id: `content/en/finance/reconcile/match.md` is `finance.reconcile.match`, and `index.md` is the page itself. Only the English page file has `sections:`, and it must list every child in screen order. Only English files need `sources:`. In the pop-up the body is shown up to its first `##`; anything after that appears only on the docs page.

```md
---
title: Avatar
summary: The picture that stands for you in rtylr.
sources:
  - clients/app/src/features/settings/Settings/components/Account/Account.tsx
---

Your team sees your avatar as a small round picture in rtylr. It helps them spot you quickly.
```

**Commands**

| What                 | Command, from the repository root                                         |
| -------------------- | ------------------------------------------------------------------------- |
| Build and check text | `pnpm -C clients --filter @voxire/guide build`                            |
| Tests for a folder   | `clients/app/scripts/vitest.sh run <folder>`                              |
| Types                | `pnpm -C clients/app typecheck` and `pnpm -C clients/app typecheck:tests` |
| Browser tests        | `pnpm -C clients/app exec playwright test <name>`                         |
| Docs site            | `pnpm -C clients/web/docs docs:build`                                     |

**Traps that already cost time**

- The build finds markers by reading `topic="..."` and `guide="..."` as plain text in `.tsx` files. An id built from a variable is reported as unused.
- The commit hook does not format files under `clients/packages/`. Run prettier there by hand with `clients/app/.prettierrc`.
- The push hook runs a large test suite and also reads `~/Development/pos`. Failures that name `pos/...` come from that folder, not from this branch. Never use `--no-verify`.
- A pull request once broke main because two branches both changed the lockfile. Before merging, fetch main and stop if both sides changed a `package.json`, lockfile, workspace or Cargo file.
- Merging to main deploys to production, through a slow shared queue. "Merged" is not "live": check the live site before saying so.
- Arabic and French button names in the text must be copied from `clients/app/src/locales/{fr,ar}`, not translated again.
- The help text must describe what a person sees, so check the locale files too: the module `flow` is shown as "Work" and `erp` as "Operations".

**No approvals to wait for**

On 2026-12-28 Abed asked for everything to be finished without stopping: build, push, merge, switch on for all users, then plan 3. That covers this plan and plan 3, nothing else. These take the place of Abed's approval, so none may be skipped:

- Every explanation is checked against the code by an agent that did not write it. An explanation that cannot be proven is removed, not guessed.
- Every check on a pull request is green before it is merged. Never use an admin override or skip a check.
- The switch goes on for Two Shots Coffee first. It goes on for everyone only after every area passed there.
- If anything is wrong after that, switch it off first, then fix it.

Stop and ask only for these: a sign-in or permission you do not have, a change that would delete or alter real business data, a check that cannot be made green, or something the plan does not cover that is hard to undo. Leave a comment on the board task, carry on with whatever does not depend on it, and never work around a missing permission.

**Tracking.** Every RTYLR task is tracked on the Overbuilt board, project `01a29778-6cc9-7605-a4de-15bed39a1a51`: find or create the task, claim it, comment the result and complete it. This work is GUIDE-6. GUIDE-5 is the Help Center search, which waits for it. Every pull request needs screenshots (390px, desktop, Arabic) and Auto-fix switched on, never auto-merge.

**Splitting the work.** Tasks 1 and 2 come first and are done by one agent. After that, areas can go to different agents, at most two at a time, each in its own worktree and branch, because their files do not overlap. Three shared files will conflict and are easy to merge: `clients/web/docs/lib/strings.ts`, `PageHeader.tsx` and `label.tsx`.

## Decided by Abed on 2026-12-26

1. **Markers before search.** Plan 3 (Help Center search) pauses after its first task and resumes after this plan.
2. **Coverage: what needs explaining.** This replaces "every field and every button" for the first release. The rest can follow later.
3. **All areas, released together.** Nothing new shows until all of them are ready.
4. **A sample per area** goes on the board task with screenshots, for Abed to read at any time. Since 2026-12-28 nobody waits for an answer. A second agent checks every topic.

## Not in this plan

POS and its desktop build: most POS screens are not translated today, and the spec gives them their own phase. Public pages (menus, careers, pager display) are left out by the spec.

## What gets a marker

A **page** gets one, beside its title. A **section** gets one when its title does not say what it is for. A **field or button** gets one only when at least one of these is true:

1. Its name is a business or rtylr term: Reconcile, Accrual, Segment, Cycle, Reorder point.
2. It changes something the person cannot see from there: another screen, stock, money, a teammate's access, a message sent to someone.
3. It cannot be undone, or undoing it takes work.
4. It expects a certain format, unit or rule that the screen does not show.
5. Two controls on the screen could be mistaken for each other.

Never: Name, Phone, Email, Notes and similar; Save, Cancel and Close; navigation and menu items; icon-only toolbar buttons; table rows (explain once at the column header).

If one screen has more than 8 markers outside its page title, the reviewer checks each of the extra ones against the five reasons and removes those that only just qualify.

## Areas, in working order

Counts are fields, action buttons and headings found in the code on 2026-12-26. They are the ceiling, not the target: the rule above should leave a third to a half.

| #   | Area                                                                                   | Module id                      | Ceiling |
| --- | -------------------------------------------------------------------------------------- | ------------------------------ | ------- |
| 1   | Home, team, groups, permissions, billing, security, notifications, settings, developer | `hub`                          | 245     |
| 2   | Work                                                                                   | `flow`                         | 335     |
| 3   | Finance                                                                                | `finance`                      | 186     |
| 4   | HR                                                                                     | `hr`                           | 248     |
| 5   | Operations                                                                             | `erp`                          | 134     |
| 6   | CRM                                                                                    | `crm`                          | 270     |
| 7   | Menu, orders, QR codes, design                                                         | `menu`                         | 152     |
| 8   | Insights, Recruit, Rennili pager                                                       | `insights`, `recruit`, `pager` | 262     |

Area 1 covers account and business settings only. Each app's own settings page (`/settings/finance`, `/settings/hr` and so on) belongs to that app's area. Area 1 adds no topics under `hub.account`: that page is released, so they would show at once.

Where to find the screens: `routes.tsx` and `navigation.ts` in the module. Hub and Menu are in `clients/app/src/shell/navigation.tsx`, `clients/app/src/router.tsx` and `clients/app/src/features/settings/settingsRoutes.tsx`. Work's settings are also in `settingsNavigation.ts`. The pager has only `routes.tsx`.

Screens behind a flag that is off in production (`app.flow.previewRoutes`, `app.flow.labelCreate`, `app.flow.previews`, `app.flow.releases`, `app.flow.changelog`, `app.pos.register`) are listed in the area's inventory and skipped. They get markers when they launch.

## Global Constraints

- Read `AGENTS.md` first. pnpm only, as `pnpm -C clients ...`. No new dependencies.
- `cargo` is not on PATH: `~/.rustup/toolchains/stable-aarch64-apple-darwin/bin/cargo`, run from `services/onion`.
- `src/generated/` and `voxie/gen/` are generated. Never edit or commit them.
- A topic describes only what the code does today. No claims about security, compliance, retention or billing beyond that. Prices in USD. No em dashes.
- Summary at most 140 characters. The body stands alone, because the pop-up shows no other context. About 40 to 100 words.
- Topic ids have two segments for a page and three for anything on it, for example `finance.reconcile.match`.
- Every topic exists in `en`, `fr` and `ar`, and lists its `sources`.
- Works at 390px, in light and dark, and mirrored in Arabic. No marker inside another control. Theme tokens only.
- Never test against production data. Local apps default to the production API, so set `API_URL` to a stub or a local server.
- Commits: one per file or logical unit, content one per language, short imperative subject, no prefixes, no attribution lines. Push and merge as described under "No approvals to wait for".

## Review Focus

1. An explanation says something the code does not do. A reader acts on it with real money or real staff records. Every claim is checked by an agent that did not write it.
2. A merged but unreleased area shows up early: as a marker, a Help button that does nothing, or a page on docs.rtylr.com. Task 1.
3. A person without permission for a control sees a marker for it. The marker is rendered inside the same condition as the control.
4. A crowded table header or a 390px form breaks because of a marker. Browser check in each area.
5. A screen changes between writing and release, and its text is no longer true. Task R1 re-checks all of them.

---

### Task 1: Hide unreleased areas

**Files:**

- Create: `clients/packages/guide/src/catalogue/released.ts`
- Modify: `clients/packages/guide/node/build.ts`, `clients/packages/guide/src/types.ts`, `clients/packages/guide/src/index.ts`, `clients/app/src/shared/components/ui/label.tsx`, `clients/packages/guide/src/GuideMarker.tsx`, `clients/app/src/shell/PortalGuide.tsx`, `clients/packages/config/src/flags.ts`
- Create: `services/onion/internal/modules/organization/sql/schema/shared/feature_flags_guide.sql`, registered the same way as `feature_flags_pos.sql`
- Test: `released.test.ts`, `GuideMarker.test.tsx`, `PortalGuide.test.tsx`

**Interfaces:**

```ts
// released.ts
/** Page topics whose markers everyone sees. The rest need the flag. */
export const RELEASED_PAGES: readonly string[] = ['hub.account'];
/** Page topics on docs.rtylr.com. Published first on release day, so no link is dead. */
export const PUBLISHED_PAGES: readonly string[] = ['hub.account'];
export function isReleased(topicId: string): boolean; // a child follows its page

// types.ts, on GuideContextValue
/** Shows topics that are not released yet. */
showUnreleased?: boolean;

// exported from @voxire/guide
/** False for a topic this person cannot see yet. Labels and headers then render as if they had no guide. */
export function useTopicAvailable(topic: string): boolean;

// flags.ts
APP_GUIDE_ALL_AREAS: 'app.guide.allAreas' // production default false
```

- [ ] **Step 1: Write failing tests**
  - `isReleased('hub.account.phone')` is true; `isReleased('hub.accounting')` and `isReleased('flow.board')` are false.
  - A marker for `flow.board` renders nothing and does not count towards the Help button unless `showUnreleased` is true. A marker for `hub.account` always renders.
  - `PortalGuide` passes `showUnreleased` from the flag.
  - `docs.json` holds only pages in `PUBLISHED_PAGES`.
  - `Label` with an unreleased `guide` gives exactly the markup it gives without `guide`. Today it changes the spacing even when the marker shows nothing, so every form would shift on merge.
- [ ] **Step 2: Run and see them fail:** `clients/app/scripts/vitest.sh run clients/packages/guide clients/app/src/shell/PortalGuide.test.tsx`
- [ ] **Step 3: Implement.** Filter in `write()` in `node/build.ts`, not in `docsPages`, whose own tests use other pages. `Label` uses its marker layout only when `useTopicAvailable` is true. The seed inserts the flag with `enabled` FALSE and `rollout_percentage` 0, and a re-run only refreshes its description.
- [ ] **Step 4: Run the tests, the guide build and the docs tests** (`clients/app/scripts/vitest.sh run clients/web/docs`), **then commit**

### Task 2: Help button in Work, Insights and Rennili, and markers in shared parts

**Files:**

- Modify: `clients/app/src/modules/flow/layouts/FlowLayout.tsx`, `clients/app/src/modules/insights/InsightsHeader.tsx`
- Modify: the page header of each module (`shared/components/dash/PageHeader.tsx`, and those in `crm`, `finance`, `erp`) and the field label parts in `hr` and `crm`
- Modify: `clients/app/src/modules/pager/shared/components/RenniliStaffGate.tsx` (its `StaffShell`), `clients/app/entrypoints/rennili/vite.config.ts`
- Test: beside each changed part

**Interfaces:** each page header and field label part takes `guide?: GuideTopicId`, as `Label` in `clients/app/src/shared/components/ui/label.tsx` does. Without it, or while the topic is not available, the output is unchanged. The dash header shows it through its existing `titleAdornment` slot. The CRM header is in `crm/shared/components/ui.tsx`. HR, Work, Insights and Recruit have no shared header: place `GuideMarker` beside the heading there.

The Rennili staff pages use their own shell, so markers there show nothing today. Wrap `StaffShell` in `PortalGuide`, give its header the Help button, and add the `guideContent()` plugin to its Vite config. Public pager pages get neither.

- [ ] **Step 1: Write failing tests:** with `guide`, a marker sits beside the title or label and outside the `<label>` and `<h1>`; without it, the markup is identical to before. The Help button appears in the Work, Insights and Rennili staff headers only when the page has markers. A marker on the Rennili board shows its text.
- [ ] **Step 2: Run and see them fail**
- [ ] **Step 3: Implement,** then check the Work and Insights headers at 390px in English and Arabic
- [ ] **Step 4: Commit,** one per part

### Tasks 3 to 10: One per area, in the table's order

Each area follows the same steps. The brief for an area names its row in the table and its screens.

**Files:**

- Create: `docs/superpowers/guide-inventory/<module>.md`
- Create: `clients/packages/guide/content/{en,fr,ar}/<module>/<page>/*.md`
- Modify: the area's components, to place markers
- Modify: `clients/web/docs/lib/strings.ts`, with the module's name in three languages

- [ ] **Step 1: Inventory.** Open every screen's code, dialogs and empty states included. List each page, section, field and button with: marker or not, which of the five reasons, topic id, source files. This file decides what is written.
- [ ] **Step 2: Check the inventory.** A fresh agent looks for missed screens and for markers that meet none of the five reasons.
- [ ] **Step 3: Write in English.** For each topic, read the handler and the server code behind the control first. List `sources`.
- [ ] **Step 4: Check the facts.** A fresh agent on the most capable model tries to prove each statement wrong against the code. Every finding is fixed or answered with a file and line. Then write the `origin/main` commit the facts were checked against at the top of the inventory file. Task R1 needs it, and a branch commit can disappear after a squash merge.
- [ ] **Step 5: Write French and Arabic** from the checked English, using the exact words the app shows for its buttons and menus in that language. A fresh agent reviews them with the `french-copy-review` and `arabic-copy-review` skills.
- [ ] **Step 6: Place the markers,** each inside the same permission condition as its control
- [ ] **Step 7: Verify:** the guide build has no warnings for this module; typecheck, eslint on changed files, and the area's own Vitest folder pass. Then add the area's pages to `PUBLISHED_PAGES` temporarily, run `docs:build`, and undo it: otherwise a docs problem stays hidden until release day.
- [ ] **Step 8: Browser check** against stubs, with `**/hub/feature/v1/features/me` overridden to answer `app.guide.allAreas` enabled (`stubMobileSession` answers no flags): each screen at 390px and desktop, English and Arabic. No overlap, no sideways scrolling, pop-up inside the screen.
- [ ] **Step 9: Sample on the board:** five topics in three languages, chosen for risk and not for looks, and screenshots of the two busiest screens. Do not wait. If Abed answers later, the changes apply to the whole area and to the rule for later areas.
- [ ] **Step 10: Pull request.** Hidden in production. Merge once every check is green, then confirm on the live site that nothing changed.

Steps 1 to 5 of one area may run while steps 6 to 8 of the one before it run, since they touch different files. At most two areas at once, on this computer or across agents. Finish the first area completely before starting the second, because what its two checks turn up can alter the way the others are written.

### Task R1: Re-check before release

- [ ] **Step 1:** For every topic, find what changed since the commit in its area's inventory file: `pnpm -C clients --filter @voxire/guide changed <commit>` lists the topics. Re-check the facts of each topic whose sources changed, in all three languages.
- [ ] **Step 2:** Turn the flag on for Two Shots Coffee only. Keep the flag's own rollout at 0, or it releases to everyone. Add a rule with the condition `business_id` equals that business (look the id up, do not guess) and rule rollout 100. Check that no other rule or target exists. Only then set the flag's `enabled` to true, since rules do nothing before that. Walk every area live in Chrome in one language per area, rotating English, French and Arabic, and with one account that is not an owner. "Read more" links of new areas lead nowhere until R2 publishes the pages, so check those there.
- [ ] **Step 3:** Measure what a page loads. Text is loaded per module on first use. If a module's text for one language is over 60 KB compressed, split it by page before release.

### Task R2: Release

- [ ] **Step 1:** Add every page to `PUBLISHED_PAGES`, run `docs:build` yourself (the docs check on GitHub runs only when `clients/web/docs` changes), and merge. Confirm every docs address answers 200 in three languages.
- [ ] **Step 2:** When every area passed in Two Shots Coffee, set the flag's rollout to 100. Check live, on rennili.rtylr.com too. If something is wrong, set `enabled` to false; open tabs follow after a reload.
- [ ] **Step 3:** Complete GUIDE-6, and create a board task due a week later to remove the flag and both lists, so no dead switch stays behind.

Then plan 3 (Help Center search) resumes at its Task 2. If it ships before this release, its topic list must leave out pages that are not released.
