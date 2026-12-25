# In-app guide markers: design

Date: 2026-12-25
Status: draft, awaiting approval

## Intent

People using rtylr should be able to learn what anything on screen is, and how it works, without leaving the screen or asking someone. A small question-mark marker sits next to each thing worth explaining. Hovering shows a one or two line description. Clicking opens a pop-up with the fuller explanation and a link to the matching documentation page.

It serves four groups at once: new business owners setting up, staff who were never trained, existing users who have not discovered deeper features, and the support team, who should get fewer "how does this work" questions.

It must be possible for each person to turn the guide off.

## Goals

- One shared marker used everywhere, with the same behaviour on every screen.
- Coverage of everything significant: every page, section, setting, field and button, obvious ones included.
- Each explanation is written once and feeds the hover line, the pop-up, the Help Center and the docs page.
- English, French and Arabic from the first release of every topic, with correct right-to-left layout.
- A person's choices (guide on or off, markers they dismissed) follow their account across devices.
- Works at 390px wide and on touch screens.

## Non-goals

- Public pages (customer menu, careers pages). Visitors are not the audience. The owner-side screens that configure those pages are covered.
- Images or video inside pop-ups.
- An "Ask Caret" button in the pop-up.
- A business-wide default set by the owner.
- Usage analytics on markers.
- An editing screen for guide content. Content is files in the repository.

## Anti-goals

These would make the feature a failure even if it technically works:

- An explanation that describes behaviour the product does not have. Wrong help is worse than no help.
- Marker text and docs text that disagree.
- Markers that break a layout, overlap content, or push a form past the screen edge at 390px.
- A marker placed inside another clickable element.
- A preference that silently fails to save and comes back on the next device.

## Current state

- `clients/app/src/shared/components/ui/tooltip.tsx` is a working hover tooltip used by one screen. 274 files use the browser `title` attribute instead.
- `clients/packages/ui/src/components/Popover.tsx` wraps Radix Popover. The portal also has `dialog.tsx` and `sheet.tsx`.
- `clients/app/src/shared/hooks/useOnboardingTour.ts` runs a 6-step Shepherd tour on first login and records completion on the server through `onboardingClient.markOnboarded`. `GetMeResponse.onboarded` carries the flag.
- `clients/app/src/features/extras/HelpCenter.tsx` lists 8 hardcoded English links to docs.rtylr.com.
- Theme and layout preferences are stored in the browser (`zustand` `persist`), so they do not follow the account. The one per-user value already saved on the server is the portal layout (`hub/portal/v1`, used from `clients/app/src/shell/portalLayout.ts`); its save and revert pattern is the one to reuse.
- The first-login tour only runs for people who can manage the team, so invited staff never see it.
- There is no single "Hub" module. `clients/app/src/features` holds about 20 hub areas, and module settings such as Flow and HR settings also sit under `/settings`.
- `clients/web/docs` renders about 16 English `.txt` Markdown pages from its `docs/` folder through `lib/content.ts`. It has no language support.
- The portal top bar lives in `clients/app/src/shell/PortalShell.tsx`.
- The portal and POS both consume `@voxire/ui` and `@voxire/i18n`.
- POS: only 4 source files use translations and `HelpOverlay.tsx` is hardcoded English. The only Tauri configuration in the repository is `clients/pos/core`, so "the desktop app" is the POS native build, not a wrapper around the portal.
- The eye icon is used in 17 portal screens for show and hide, which is why the marker is a question mark.

## Decisions made by Abed

| Topic              | Decision                                                                                                                                                                                                       |
| ------------------ | -------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| Icon               | Question mark in a circle                                                                                                                                                                                      |
| Pop-up content     | Text plus a "Read more" link to docs                                                                                                                                                                           |
| Coverage           | Everything significant, at the heavier density: every field and every button                                                                                                                                   |
| Preference storage | Per person, saved on the server, follows the account                                                                                                                                                           |
| Visibility model   | Markers on by default. "Got it" hides one marker for that person. A Help button in the header shows all markers on the current page again. A settings switch turns the whole guide off, header button included |
| Existing users     | Markers on, with a one-time note explaining what they are and where to turn them off                                                                                                                           |
| Surfaces           | Portal modules, POS, desktop app. Public pages left out                                                                                                                                                        |
| First content      | Hub and settings                                                                                                                                                                                               |
| Writing            | A drafting agent writes; a second specialist agent that has studied the code and is strong in English, French and Arabic reviews                                                                               |
| Docs               | Missing docs pages are written as part of this work, in all three languages                                                                                                                                    |
| Help Center        | Becomes a searchable list of the same content                                                                                                                                                                  |
| Content approach   | A: write once in a shared guide folder                                                                                                                                                                         |

### Decided after the builder review

- **First content release:** core hub only. Home, team, permissions, billing, security, notifications and account settings. Module settings ship with their module. Menu, orders and QR codes are their own later step.
- **Density limit:** layout wins. Every field and action button gets a marker except Save, Cancel and Close, navigation and menu items, and icon-only toolbar buttons. Those are explained in their section's topic. This list is the definition of complete coverage for a screen.
- **Staying true:** each topic records the source files it describes. When a pull request changes those files, a check lists the topics that need a second look. This is part of the foundation.

## Approaches considered

**A. Write once, shared guide folder (chosen).** Each topic is one small file per language holding a title, a summary line and a body. The docs site renders it; the portal and POS read the same file for the hover line and pop-up. Text cannot drift and the reviewer reviews one thing. Costs a build step and a change to how the docs site finds content.

**B. Portal locale files as the source.** Topics live in JSON locale files and docs pages are generated from them. No new folder, but long-form text in JSON is hard to write and review.

**C. Two separate sets.** Short marker text in locale files, docs pages written by hand, joined by a topic id. Fastest start, but every topic is written twice in three languages and the two drift.

A was chosen because at hundreds of topics in three languages, writing each once is the only version that stays correct.

## Design

Items marked (call) are the designer's choices, not Abed's, and are open to correction.

### Content

- (call) A new shared package, `clients/packages/guide`, owns the content, the build step, and the marker component, so the portal, POS and docs site all take them from one place.
- A topic has a stable dotted id such as `finance.reconcile.matching`. Its file path mirrors the id, one file per language.
- Each topic lists the source files it describes, which feeds the changed-source check.
- Each file has a title, a summary of at most about 140 characters for the hover line, and a Markdown body. (call) The pop-up shows the body up to its first second-level heading; anything after that appears only on the docs page.
- The build step fails if a topic is missing in any of the three languages, if a summary is too long, or if code refers to a topic id that has no file. It warns on topic files no code refers to.
- (call) Topic ids are generated as a TypeScript type so a marker with a wrong id fails the typecheck.
- (call) Guide text is loaded by the guide package itself, per module and per language on demand. It does not go through the portal's translation files, because the portal loads all of those on first paint. Interface strings such as "Got it" stay in the normal locale files.
- (call) Docs pages are per page and per section. Field and button topics are anchored entries inside their parent's docs page, and "Read more" links to that anchor. Thousands of one-paragraph docs pages would be worse documentation than a complete page per screen.

### The marker

- A real button with an accessible name built from the topic title. Visible icon is small; the touch target is at least 44 by 44 pixels.
- Hover or keyboard focus shows the summary. Click, Enter or Space opens the pop-up. On touch there is no hover step: a tap opens the pop-up.
- The pop-up holds the title, the body, "Read more" (opens the docs page in the reader's language) and "Got it". Escape closes it and focus returns to the marker.
- (call) Anchored popover on wide screens, bottom sheet on narrow ones, using the existing Popover and sheet pieces.
- Uses logical properties so it mirrors in Arabic. Colours come from existing theme tokens.
- Never rendered inside another interactive element. A button's marker sits beside the button.
- (call) Repeated controls get one marker, not one per repeat: a table's row actions are explained once at the column header.
- (call) Fields get their marker through the shared field and label components where those exist, so a form is covered by passing a topic id, not by hand-placing icons.

### Visibility and preferences

- The server stores, per user: guide enabled (default on), the list of dismissed topic ids, and whether the one-time note was seen. (call) These are per user, not per business, since a person learns a concept once.
- The contract change goes in `voxie/api/hub/portal/v1`, beside the saved navigation layout, and the values are stored as a new column on the existing `portal_preferences` row. Changes are sent as add and remove operations, so two devices dismissing different markers do not overwrite each other.
- Changes apply immediately on screen. If saving fails, the change is reverted and the person is told.
- Settings switch: in account settings. Off hides every marker and the header Help button. The Help Center guide stays available.
- (call) Account settings also gets "Show all dismissed markers again".
- Header Help button: in the portal top bar. While on, every marker on the current page is shown, dismissed ones included, until it is pressed again. (call) A dismissed marker opened in this mode offers "Show this again" in place of "Got it".
- One-time note: pointing at a marker and at the settings switch. (call) Shown once to every user, new or existing, invited staff included, tracked by the "note seen" value. It is not a step in the first-login tour, because that tour skips staff.

### Help Center

- The hardcoded article list is replaced by the guide catalogue: searchable by title, summary and body, grouped by module, in the reader's language.
- (call) It shows only modules the person has access to.

### Docs site

- Gains English, French and Arabic, with right-to-left layout for Arabic, and reads topic content from the guide package.
- (call) The existing 16 English pages are moved into the same structure and translated, so French and Arabic docs are complete pages and not fragments.

### Writing process

- Per module: the drafting agent reads the module's code and existing docs and writes every topic in all three languages. The reviewing agent, started fresh with access to the code, checks each topic for accuracy against what the code does and for language quality, using the repository's Arabic and French copy review guidance.
- Text describes only behaviour that exists. No claims about security, compliance, retention or billing beyond what the product does. Prices in USD. No em dashes.
- A module's content ships only after the reviewer's findings are resolved.

### Delivery order

This is several projects. (call on the order after Hub.)

1. Foundation: guide package and build step, the changed-source check, marker, server preferences, settings switch, header Help button, one-time note, Help Center, docs site languages. Ships with core hub content. (call) Inside this phase one screen is built end to end first (marker, pop-up, docs page, three languages) and shown to Abed before any bulk writing, because the content format is costly to change once hundreds of topics exist.
2. Portal modules, one at a time, each with its own settings pages: Flow, HR, Finance, CRM, ERP, Insights, Recruit, Pager. Then the remaining hub areas: menu, orders, QR codes, automations, developer, extensions and the rest.
3. POS and its native desktop build. POS needs its own groundwork first because most of its screens are not translated today; that groundwork is planned when this phase starts.

Each phase gets its own plan. This document is detailed enough to plan phase 1; phases 2 and 3 reuse it.

## Constraints

- Follow `AGENTS.md`: reuse existing components, keep text in the locale system, update all three languages together, check RTL, preserve keyboard and focus behaviour, no hand-edited generated code, contract changes through `make -C voxie generate`.
- Mobile first. Nothing ships that fails at 390px.
- Server-side authorization is unchanged. The guide reveals nothing a person could not already see.
- Screenshots in every PR with a visible effect, including Arabic and mobile.

## Left to the builder

- Exact contract shape, storage schema and migration for the preferences.
- File format details, build tooling and how generated resources plug into `@voxire/i18n`.
- Component API and the breakpoint between popover and sheet.
- How the docs site routes languages.
- Which shared field and label components take the topic id, after surveying each module.
- The count of topics per module, measured when that module is planned.
