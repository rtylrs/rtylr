# Hub guide inventory

English explanations checked against `origin/main` at `25dfe08428bc84d64dc6ec6bdb94ddba0674e92f`.

The route map is in `clients/app/src/router.tsx`, `shell/navigation.tsx` and `features/settings/settingsRoutes.tsx`. Access checks live in `shared/utils/BusinessRoute.tsx` and `shared/utils/canAccessPortalPath.ts`. Paths below start at `clients/app/src/features/` unless otherwise noted. The settings component prefix is `settings/Settings/components/`.

Each route heading gives the page topic. Put that marker beside the visible title. The child topics below follow screen order. Reasons are 1 for a product term, 2 for an effect elsewhere, 3 for a hard-to-reverse action, 4 for a hidden rule and 5 for easily confused choices. Keep each child within the condition that displays its control. Reuse one topic for repeated controls. Never put a marker in a label, button, menu item or table row.

Across all pages, omit breadcrumbs, tabs used only for navigation, ordinary text inputs, Save, Cancel, Close, Back, pagination, loading indicators, retry and refresh, clear search, status messages, icon tools and repeated row actions. Empty or failed lists keep their existing recovery actions. A screen replaced entirely by a spinner, error or access denial has no marker until it renders its content.

## People and access

### `hub.home` at `/`

Source `home/Home.tsx`.

- `hub.home.request` (2, 5) beside Request access when the form is visible. Distinguish requesting access from opening an available app.
- Omit the welcome description, search, shortcuts, app links, app chooser, Rennili link, request feedback and no-apps message. Explain app availability in the page topic.

### `hub.team` at `/team`

Source `team/Team.tsx`.

- `hub.team.requests` (2) beside pending requests, once for Grant.
- `hub.team.licenses` (1, 5) beside the license column heading. Distinguish app licenses from member type. Provide a visible mobile position when the column is hidden.
- `hub.team.selection` (4) by the selected count. Select all is page-based and previous selections can remain.
- `hub.team.add-group` (2) in the add-to-group dialog beside its title.
- `hub.team.deactivate` (2, 3) in both single and bulk confirmations. Check skipped owners and partial success before writing. Explain the seat savings note only for single deactivation.
- Omit Add member navigation, member count, search, type and status filters, clear filters, empty-list invite link, individual checkboxes, row menu, edit, disabled items, choice of group and clear selection.

### `hub.invite` at `/team/invite`

Sources `team/InviteUser.tsx` and `team/PermissionProfilePicker.tsx`.

- `hub.invite.method` (2, 5) beside authentication. Explain email invitation versus manual credentials, including the activation state shown on review.
- `hub.invite.member-type` (2, 5) beside the type selector in both modes. Explain the admin and member branches.
- `hub.invite.licenses` (1, 2) beside app selection for members.
- `hub.invite.locations` (2, 4) beside POS locations for members. Review how location assignment can fail separately from invitation.
- `hub.invite.profiles` (1, 2, 5) beside the profiles heading when apps are selected. Include the no-profile case.
- `hub.invite.seat-cost` (1, 2, 4) inside the single invitation preview when seatCount >= includedSeatLimit and pricePerSeatCents > 0. Describe the displayed estimate only.
- `hub.invite.group` (2) beside the optional group. Distinguish this from individual app choices.
- `hub.invite.bulk` (2, 4) by the bulk address list. Explain parsing, common choices, sending and checking individual outcomes.
- Omit the mode tabs, progress steps, name, email, username, password and visibility button, app rows, no-location recovery button, review values, result rows, Back and Next. The page and method explain final submission. Reuse the same access topics in bulk mode.

### `hub.member` at `/team/$id`

Sources `team/MemberDetail.tsx`, `team/PendingInvitation.tsx` and `team/PermissionProfilePicker.tsx`.

- `hub.member.resend` (2) by the resend action only for a pending invitation with `canResend`.
- `hub.member.member-type` (2, 5) beside the editable type field. Include what changes for app choices.
- `hub.member.profiles` (1, 2) by profile selection for editable app assignments. Separate licensing from permission grants.
- `hub.member.locations` (2, 5) beside POS location choices. Cover saved member edits and immediate owner or admin toggles, only where those controls render.
- `hub.member.effective-access` (1, 5) by effective access. Contrast app assignments, sources, permissions and scopes, including an empty result. Check the effective app badges against their direct assignment wording.
- `hub.member.groups` (2) beside group membership. Explain removing a group separately from deactivating a person.
- `hub.member.deactivate` (2, 3) beside the non-owner deactivation action, once before confirmation. Cover the conditional seat savings note.
- Omit name, avatar, badges, edit, app rows, assign-app shortcut, no-location recovery, groups link, individual remove buttons and repeated confirmation. Loading and missing member states have no detail title.

### `hub.groups` at `/team/groups`

Sources `team/Groups.tsx`, `team/NewGroupDialog.tsx` and `team/GroupForm.tsx`.

- `hub.groups.delete` (2, 3) in the delete confirmation. Verify the impact on members and other assignments.
- Omit search, new-group launchers, empty search and list actions, group rows, member and profile counts, name, description, color and submit. Use the shared app controls below in the new-group dialog. Creation opens the detail page.

### `hub.group` at `/team/groups/$id`

Sources `team/GroupDetail.tsx`, `team/GroupForm.tsx` and `team/PermissionProfilePicker.tsx`.

- `hub.group.license` (1, 2) at the shared license column heading in creation and editing.
- `hub.group.profiles` (1, 2, 5) at the shared permission-profile heading. Explain the dependency on the license.
- `hub.group.members` (2, 5) beside Add members, also in the empty membership state. Distinguish adding and removing members from saving edited group details.
- Omit the General heading, name, description, color, tabs, individual switches and pickers, remove icons, candidate list checkboxes, page controls, unavailable and all-already-added states, and repeated submit.

### `hub.permissions` at `/roles`

Sources `permissions/Roles.tsx` and `permissions/PermissionChecklist.tsx`.

- `hub.permissions.application` (2, 4) beside the creation dialog app selector. Changing apps clears checked permissions. The edit dialog has no app selector.
- `hub.permissions.checklist` (1, 2) beside the permissions heading in creation and editing. Explain filtering versus changing checked permissions.
- `hub.permissions.archive` (2, 3) in the archive confirmation. Check what happens to existing assignments.
- Omit New, Edit, Archive row icons, name, description, counts, search, no matches, individual permissions and dialog submit. Preserve separate create, edit and archive checks.

### `hub.audit` at `/audit`

Source `activity/Audit.tsx`.

- `hub.audit.export` (4) beside CSV export. Explain the current page and applied filters.
- Omit actor, action and target search, severity filters, entries, ranges, pagination and empty state. Cover page-local filtering in the page topic.

## Account and business settings

### `hub.settings` at `/settings`

Sources `settings/SettingsOverview.tsx`, `settings/SettingsModal.tsx` and `settings/settingsRoutes.tsx`.

- Omit section links, account, business and app headings, back controls, modal navigation and the existing Guide Help button. Explain the scope of the sections in the page topic.

### `hub.security` at `/security`

Source `security/Security.tsx`.

- `hub.security.authentication` (1, 2) beside personal two-factor setup. Cover setup steps and when disabling is unavailable.
- `hub.security.organization` (2, 5) beside the organization policy only with `canManageOrganizationMfa`. Distinguish requiring enrollment from enabling an individual's authenticator.
- `hub.security.recovery` (3, 5) beside recovery codes. Explain how they differ from an authenticator challenge, including the backup step.
- `hub.security.sessions` (2, 3) beside Sign out all sessions. Verify the current session separately.
- Omit status, setup QR and key, copy, code fields, next, verify, done, repeated disable confirmation, individual session and trusted-device entries. The account page's existing security topics stay unchanged.

### `hub.businesses` at `/settings/businesses`

Source `Businesses/Businesses.tsx` under the settings component prefix, plus `business-switcher/BusinessSwitcher.tsx`.

- `hub.businesses.create` (2, 5) by Add business. Explain why creating another business differs from adding a location, including the trial or missing-parent state.
- `hub.businesses.switch` (2, 5) by the list heading, once for switching the current workspace versus managing a business.
- `hub.businesses.delete` (2, 3) in the delete confirmation. Verify the last-owned-business rule and switching away from an active target. Avoid removal guarantees.
- Omit owner and team badges, row actions, change-logo icon, names, rename and creation form fields, current-only fallback and switcher menu. No control-specific topic should appear on a row without that control.

### `hub.general` at `/settings/general`

Source `General/General.tsx` under the settings component prefix.

- `hub.general.sender` (5) beside sender email. Distinguish it from the contact address without claiming delivery.
- `hub.general.slug` (2, 4) beside the public slug. Cover allowed characters, reserved routes and the public link.
- Omit company name, address, city, postal code, map and website links, country, unsaved state and configuration retry. Distinguish separate requests for business details and slug in the page text.

### `hub.locations` at `/settings/locations`

Source `Locations/Locations.tsx` under the settings component prefix.

- `hub.locations.stock` (1, 2, 5) by the warehouse selector in create and edit only when offered. Check automatic selection and inactive or missing warehouses.
- `hub.locations.status` (2) inside the deactivation confirmation. Compare with reactivation and verify the effect on use elsewhere.
- Omit name, address, phone, Add, Edit, row toggles, active badges, stock summaries, list refresh and empty state. Keep read-only views free of edit markers.

### `hub.industry` at `/settings/industry`

Source `BusinessType/BusinessType.tsx` under the settings component prefix.

- Omit search, group headings, industry options, selected summary and empty search. The page topic explains the local preference. Do not promise a business-wide update.

### `hub.ai-usage` at `/settings/ai`

Source `AiUsage.tsx` under the settings component prefix.

- `hub.ai-usage.allocation` (1, 2, 5) beside allocation. Explain the pool and per-person options, preserving the management condition for changing the mode.
- Omit the progress bar, remaining and over counts, reset date, retries and individual options. Explain tokens and the displayed period in the page topic.

### `hub.billing` at `/settings/billing`

Source `billing/Billing.tsx`.

- `hub.billing.seats` (1, 4) by the Seats summary. Verify active, included and billable seats, including granted plans.
- `hub.billing.charges` (1, 5) by Current charges. Explain the estimate, seats and add-ons separately from invoice history.
- `hub.billing.cycle` (4, 5) by the plan suite comparison. Monthly and yearly change local display. Verify the trial state. Do not imply a purchase or a plan change.
- Omit plan badges, renewal or trial dates, app links, single-app cards, payment provider display, invoice rows, empty states and refresh. No card editor or payment action is present here.

### `hub.domain` at `/settings/domain`

Source `Domain/Domain.tsx` under the settings component prefix. Navigation uses the custom domain add-on.

- `hub.domain.host` (2, 4) beside the custom host input. Distinguish a host from the displayed menu URL and explain connect versus update.
- `hub.domain.verify` (1, 4, 5) beside the verification title only when the challenge is visible. Explain the TXT record and verification action.
- `hub.domain.routing` (1, 2, 5) beside the routing title on a registered domain. Explain how routing differs from proving ownership.
- `hub.domain.remove` (2, 3) beside removal on a registered domain. Verify the effect on the default URL.
- Omit copy controls, DNS table cells, status and repeated buttons. Avoid timing guarantees.

### `hub.email` at `/settings/email`

Source `Email/Email.tsx` under the settings component prefix. Navigation uses the email marketing add-on.

- `hub.email.sender` (2, 5) by sender identity. Distinguish display name, From and Reply-To.
- `hub.email.smtp` (1, 4) by custom SMTP. Check host, port fallback and which fields are actually sent. The toggle reveals fields and encryption is absent from the save payload.
- Omit individual credential fields, encryption choices, submit buttons and the notifications link. No claim that mail is delivered through a particular server.

## Notifications

### `hub.notifications` at `/notifications`

Sources `notifications/Notifications.tsx`, `notifications/views.ts` and, under `clients/app/src/shared/notifications/`, `NotificationList.tsx`, `NotificationRow.tsx`, `FailedRow.tsx`, `PauseControl.tsx` and `TimeMenu.tsx`.

- `hub.notifications.pause` (2, 5) beside the full-page pause control. Distinguish pause, snooze and mute, including resuming.
- `hub.notifications.read` (2, 5) beside Mark all read only while offered. Check its scope with filters applied.
- `hub.notifications.selection` (4, 5) by the bulk selection count. Explain select all, read and unread, Done and snooze with the Done view restrictions.
- Omit the bell menu, view tabs, unread switch, app filter, keyboard shortcut dialog, per-row open, reply, mute, read, Done, snooze, undo, failed rows, time options and load more. Cover Needs you versus Done and read state in the page topic.

### `hub.notification-settings` at `/settings/notifications`

Sources `Notifications/Notifications.tsx` under the settings component prefix and, under `clients/app/src/shared/notifications/settings/`, `PreferenceGrid.tsx`, `catalog.ts`, `PushCard.tsx` and `TargetingCards.tsx`.

- `hub.notification-settings.scope` (2, 5) by the scope selector only with `canManageWorkspace`. Explain personal versus workspace choices.
- `hub.notification-settings.reset` (2, 3) beside personal reset. Verify exactly which choices it clears.
- `hub.notification-settings.email` (1, 5) by email delivery. Distinguish available modes and conditional digest time.
- `hub.notification-settings.quiet` (2, 4) by quiet hours. Explain scheduling, days and displayed time zone.
- `hub.notification-settings.push` (2, 5) by push alerts. Check device scope, blocked permissions and unsupported browsers.
- `hub.notification-settings.keywords` (2, 4) by keywords. Check length, duplicates and limits.
- `hub.notification-settings.people` (1, 2) by important people. Verify the effect of selection and removal.
- `hub.notification-settings.muted` (2, 5) by muted and snoozed items. Distinguish Unmute from Show now.
- Omit event and channel rows, unavailable channels, time inputs, day buttons, individual switches, add and remove buttons, empty lists and retries. Explain the preference grid in the page topic. Workspace mode hides the personal delivery cards.

## Developer tools and other portal pages

### `hub.api-keys` at `/api-keys`

Source `developer/ApiKeys.tsx`.

- `hub.api-keys.scopes` (1, 2) by Scopes in creation. Check the initial selection and avoid promising unverified access.
- `hub.api-keys.copy` (3) in the new-key result dialog only when a value was returned. Explain how this differs from the list.
- `hub.api-keys.revoke` (2, 3) in the revocation confirmation.
- Omit New key launchers, name, individual scopes, repeated copy and revoke controls and empty state.

### `hub.webhooks` at `/automations/webhooks`

Sources `developer/Webhooks.tsx` and `clients/app/src/shared/lib/webhookUrl.ts`.

- `hub.webhooks.endpoint` (2, 4) beside Endpoint URL. Check server rules as well as client URL parsing.
- `hub.webhooks.events` (1, 2) by Events. Confirm supported events.
- `hub.webhooks.secret` (1, 3) in the returned-secret dialog. Explain where to use the value without displaying sample credentials.
- `hub.webhooks.rotate` (2, 3) in the rotation confirmation. Verify how the previous secret is affected.
- `hub.webhooks.delete` (2, 3) in the deletion confirmation.
- Omit new-webhook launchers, individual events, copy and row actions.

### `hub.automations` at `/automations`

Source `automations/Automations.tsx`. Both automation routes require CRM access.

- `hub.automations.delete` (2, 3) in the delete confirmation.
- Omit search, status filter, new and edit links, no matches, load retry, per-row run counts, pause, resume and delete icons. Explain status and draft restrictions in the page topic.

### `hub.automation` at `/automations/new`, including editing by id

Source `automations/AutomationBuilder.tsx`.

- `hub.automation.trigger` (1, 2) beside the trigger label. Explain the order event, new paused state and existing triggers.
- `hub.automation.actions` (2, 4) beside the add-email control. Check recipient and action requirements, including existing unsupported actions.
- Omit name, subject, body, individual remove icons, legacy notices, retry, breadcrumbs and submit. Verify how edits preserve status.

### `hub.extensions` at `/extensions`

Sources `extensions/Extensions.tsx` and `extensions/GitHubConnection.tsx`.

- `hub.extensions.github` (2) by the GitHub heading where the connection card is present. Cover connection and disconnection outcomes without promising external uninstall. Explain the immediate connection for other integrations in the page topic.
- `hub.extensions.activate` (2) in the feature activation dialog. Check free and paid states, trial and unavailable subscription data.
- `hub.extensions.remove` (2, 3, 5) in the removal dialog. Distinguish disabling a feature from disconnecting an integration.
- Omit search, category, Added filter, counts, price and status badges, per-card controls, Manage links, confirmation name field, repeat disconnect button, retry and reset. Keep read-only and coming-soon controls unchanged.

### `hub.caret` at `/caret`

Sources `caret/CaretWorkspace.tsx`, `caret/Buddy.tsx`, `caret/PortalPageCard.tsx`, `clients/app/src/shell/PortalShell.tsx` and `clients/packages/caret/src/components/CaretPanel.tsx`.

- Place the page topic beside the persistent workspace title, including when a chat has replaced the welcome view. The workspace uses its own header, so it needs the existing Help button there.
- `hub.caret.routines` (1, 2, 3) by the Buddy routines drawer heading. Explain pause, next run and deletion once, including no routines.
- `hub.caret.alerts` (2, 4) by the alert controls inside that drawer. Check instructions and the cap.
- Omit history navigation, recent chat, search, rename, pin, chat and project menus, project fields, composer, prompt suggestions, page links, install and settings icons, color, unread indicator and routine rows. The package's shared chat dialogs, memory and behavior settings also render outside this page. Do not mount portal-specific markers in the shared side panel.

### `hub.theme` at `/theme`

Source `extras/Theme.tsx`.

- Omit business name, logo URL, upload and Save. The page topic distinguishes selecting or uploading an image from saving business branding. Check this direct route with an owner.

### `hub.help` at `/help`

Source `extras/HelpCenter.tsx`.

- Omit search and article links. Describe existing article discovery only. Recheck this topic when GUIDE-5 adds guide search.

## Boundaries

- `/settings/account` already has `hub.account` and its released children. Add nothing under that ID.
- `/settings/currencies`, `/settings/reasons`, `/settings/register-types` and `/settings/history-flags` use `app.pos.register`. Skip until launch. Standalone POS and public routes are outside this plan.
- App-specific settings follow their app. Menu pages, order handling, QR codes and design belong to Area 7.
- Redirects for old account, billing, business, subscription, notifications, group creation, webhooks, chat, store, add-on and integration paths have no independent page content.
- `onboarding/CreateBusinessOnboarding.tsx` renders before the portal shell and guide provider. Its business name, availability feedback and creation action are outside the signed-in workspace guide. `extras/NoMatch.tsx` is a fallback, not a workspace page.
