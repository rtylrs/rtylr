# Work guide inventory

The English topics in the first group (start, projects, selection, team tasks, my tasks, today, triage, archive, views and inbox), project views, imports, releases, project settings, fields and Work settings were checked against `origin/main` at `7a3da407d784d8987e6f4d81210250c55f749bbe`. The remaining sections describe planned coverage.

Routes come from `clients/app/src/modules/flow/routes.tsx` and `clients/app/src/features/settings/settingsRoutes.tsx`. Sources below are relative to the Work module. Page topics sit beside titles. Keep control markers within the same access and feature conditions. Numbers mean product term (1), effect elsewhere (2), difficult to undo (3), hidden rule (4), or easily confused choices (5).

Omit navigation, ordinary names and descriptions, date picker navigation, simple search, sort, pagination, clear filters, view switches, Save, Cancel, Close, retry, loading and error messages, icon menus and repeated row actions. Empty lists keep their normal creation links. Explain actions shared by rows once in the surrounding topic. No marker on redirects, not found, unavailable project, access denied, GitHub callback or preview fallback. The overview, portfolio timeline, roadmap, insights and team screens stay behind their preview guard.

Shared controls follow their host. Quick creation belongs to the new task dialog in `clients/app/src/shell/PortalShell.tsx` wherever opened. The task drawer uses the same topics as full detail. The global project form lives in FlowLayout. Do not mark print output, the keyboard overlay, cards, breadcrumbs, sidebar links or context menus.

### `flow.start` at `/flow/start`

Source `features/Start.tsx`.

- Omit the two creation shortcuts and no-actions message. Explain the difference in the page topic.

### `flow.projects` at `/flow/projects`

Source `features/projects-v2/AllProjects.tsx`, `layouts/FlowLayout.tsx`.

- `flow.projects.visibility` (2,5) whether the new project appears on its creator’s profile.
- `flow.projects.software` (1,2) software project option.
- Omit colour, name, visibility filters, project and report cards, counts and no matches.

### `flow.selection` in the shared selection toolbar

Source `shared/components/BulkEditBar.tsx`, `layouts/FlowLayout.tsx`, `shared/components/TaskRow.tsx`, `features/projects/ProjectBoard.tsx`.

- Omit per-row actions. Mark the selection count once for bulk changes (2,3).

### `flow.project` at `/flow/p/$projectId (shared project title)`

Source `features/projects/ProjectViewTabs.tsx`, `features/projects/components/RecycleBinNotice.tsx`.

- `flow.project.restore` (2,3) recovering an archived project.
- Omit a second page marker. Put the active project page topic at the common heading and use the project topic for the archive notice.

### `flow.board` at `/flow/p/$projectId/board`

Source `features/projects/ProjectBoard.tsx`, `features/projects/ProjectViewTabs.tsx`, `features/projects/components/BoardSettingsPanel.tsx`, `features/projects/components/NewStatusDialog.tsx`, `features/projects/components/DeleteStatusDialog.tsx`, `features/projects/components/StatusSettingsPanel.tsx`.

- `flow.board.view` (2,5) personal layout versus project setup.
- `flow.board.columns` (1,2) how board columns relate to statuses.
- Omit the disabled hours prompt.
- `flow.board.remove` (2,3) where existing tasks go on removal.
- Omit card menu, column colours, width, collapse, add task, drag handles and older items. The project root uses this board too.

### `flow.list` at `/flow/p/$projectId/list`

Source `features/projects/ProjectList.tsx`, `features/projects/list/ListHeader.tsx`, `features/projects/list/ListToolbar.tsx`, `features/projects/list/ListCells.tsx`, `features/projects/list/ListRow.tsx`.

- Omit columns, resize, group, export icon, spreadsheet cells and subtask toggles. Cover inline edits in the page topic.

### `flow.overview` at `/flow/p/$projectId/overview`

Source `features/projects/ProjectOverview.tsx`.

- Omit milestone, member and activity links, recent comments and summary counts.

### `flow.project-timeline` at `/flow/p/$projectId/timeline`

Source `features/projects/ProjectTimeline.tsx`.

- Omit dependency warnings because the timeline receives counts without the task IDs needed to compare dates.
- Omit zoom, group, bars, date navigation, unscheduled list and board link.

### `flow.releases` at `/flow/p/$projectId/releases`

Source `features/projects/ProjectReleases.tsx`, `features/projects/releases/MarkReleasedDialog.tsx`, `features/projects/releases/ChangelogDialog.tsx`.

- `flow.releases.mark` (2,4) version and eligible tasks.
- `flow.releases.undo` (2,3) release reversal.
- `flow.releases.audience` (2,5) client versus internal notes.
- `flow.releases.regenerate` (3) replacing edited notes.
- Omit history, show older, language, download and copy. Keep releases inside the software project and releases gates and notes inside the changelog gate.

### `flow.project-calendar` at `/flow/p/$projectId/calendar`

Source `features/projects/ProjectCalendar.tsx`, `shared/components/CalendarAgenda.tsx`, `features/calendar/PlanningGrid.tsx`, `features/calendar/UnscheduledPanel.tsx`.

- Reuse `flow.calendar.schedule` and `flow.calendar.unscheduled` above the desktop grid. Omit agenda navigation and task links. Explain project scope in the page topic.

### `flow.dashboard` at `/flow/p/$projectId/dashboard`

Source `features/projects/ProjectDashboard.tsx`, `features/projects/components/ProjectSummaryCards.tsx`.

- `flow.dashboard.hours` (1,5) logged time versus estimates when estimated work is positive.
- `flow.dashboard.cost` (1,4) labour cost and incomplete data.
- Omit status counts, overdue, task creation and assignment breakdown.

### `flow.backlog` at `/flow/p/$projectId/backlog`

Source `features/projects/ProjectBacklog.tsx`, `features/projects/backlog/CycleDialogs.tsx`.

- `flow.backlog.capacity` (1,4) committed work and availability.
- `flow.backlog.start` (2,4) active cycle and date rules.
- `flow.backlog.complete` (2,5) destinations for unfinished work.
- Omit expand, collapse, quick add, task rows, empty columns and refresh.

### `flow.project-settings` at `/flow/p/$projectId/settings`

Source `features/projects/ProjectSettings.tsx`, `features/projects/components/AddProjectMemberDialog.tsx`, `features/projects/components/ProjectVisibilityField.tsx`, `features/projects/components/ProjectDeveloperModeField.tsx`, `features/projects/components/ProjectPointsScaleField.tsx`, `features/projects/components/ProjectRepositoriesPanel.tsx`, `features/projects/components/ProjectTemplatesSettings.tsx`.

- `flow.project-settings.visibility` (2,5) whether project details appear on the creator’s profile. Explain project access separately under membership and permissions.
- `flow.project-settings.developer` (1,2) software controls.
- `flow.project-settings.points` (1,4) points scale.
- `flow.project-settings.members` (2,5) project roles versus business access.
- `flow.project-settings.transfer` (2,3) change owner.
- `flow.project-settings.templates` (2) new task defaults.
- `flow.project-settings.repositories` (2) integration scope.
- `flow.project-settings.archive` (2,3) removal and recovery.
- Omit duplicate label topics. Reuse `flow.settings.labels` under the label gate. Omit member search, role rows, repository filter and name. Fields use their own dialog topics.

### `flow.fields` at `/flow/p/$projectId/settings (fields)`

Source `features/projects/components/ProjectFieldsSettings.tsx`, `features/projects/components/FieldEditorDialog.tsx`.

- `flow.fields.type` (3) fixed type.
- `flow.fields.options` (2,3) removed choices.
- `flow.fields.required` (2,4) required values.
- `flow.fields.delete` (3) existing values.
- Omit colour, option text, default value and ordering.

### `flow.import` at `/flow/p/$projectId/list (import dialog)`

Source `features/projects/import/ImportTasksDialog.tsx`.

- `flow.import.columns` (4) file mapping and how assigning a task can add a project member.
- `flow.import.summary` (3,4) preview and rejected rows.
- Omit sample download, choose another file and row list.

### `flow.new-task` in the shared new task dialog

Source `shared/components/QuickCreate.tsx`, `shared/components/EffortPicker.tsx`, `shared/components/AttachmentUpload.tsx`.

- `flow.new-task.template` (2,5) task type and template.
- `flow.new-task.attachments` (2,4) delayed uploads.
- `flow.new-task.project` (2,5) project-specific choices.
- `flow.new-task.effort` (1,5) units versus points.
- `flow.new-task.cycle` (1,5) cycle versus milestone.
- `flow.new-task.more` (4) what carries into the next task.
- Omit title, priority, description, attachments list, ordinary date controls, status and label picker.

### `flow.task` at `/flow/task/$id`

Source `features/tasks/TaskDetail.tsx`, `shared/components/TaskDrawer.tsx`, `features/tasks/components/TaskHierarchyFields.tsx`, `features/tasks/components/RelationsSection.tsx`, `features/tasks/components/DevelopmentSection.tsx`, `features/tasks/components/TimePanel.tsx`, `features/tasks/components/FollowButton.tsx`, `features/tasks/components/TaskActivityTabs.tsx`, `features/tasks/components/TaskCustomFields.tsx`, `shared/components/SubtaskList.tsx`.

- `flow.task.hierarchy` (1,2) parent and child relationships.
- `flow.task.relations` (1,2) blockers versus links.
- `flow.task.follow` (2) task updates.
- `flow.task.pin` (2) Today list.
- `flow.task.development` (1,2) branch and pull request details.
- `flow.task.time` (2,4) duration and rounding.
- `flow.task.estimate` (1,5) hours versus effort and points.
- `flow.task.mentions` (2) group mentions.
- `flow.task.call` (2) completion of CRM call.
- `flow.task.delete` (3) permanent deletion, linked CRM follow-ups and epic children.
- Omit the archive icon. Cover archive in the page topic. Omit copy, print, comment tabs, attachment list, ordinary assignee and date fields, label picker, priority and repeated row menus.

### `flow.team-tasks` at `/flow/team-tasks`

Source `features/tasks/TeamTasks.tsx`.

- Omit assignee grouping, filters and totals. Explain task scope in the page topic.

### `flow.my-issues` at `/flow/my-issues`

Source `features/tasks/MyIssues.tsx`.

- Omit filters, count, completed toggle and add task shortcut.

### `flow.today` at `/flow/today`

Source `features/focus-today/FocusToday.tsx`.

- Omit triage shortcut and empty state. Explain pins versus deadlines in the page topic.

### `flow.timeline` at `/flow/timeline`

Source `features/timeline/Timeline.tsx`.

- Omit project rows and date headings.

### `flow.calendar` at `/flow/calendar`

Source `features/calendar/Calendar.tsx`, `features/calendar/CalendarControls.tsx`, `features/calendar/PlanningGrid.tsx`, `features/calendar/UnscheduledPanel.tsx`.

- `flow.calendar.schedule` (2,4) moving and resizing tasks.
- `flow.calendar.unscheduled` (1,2) placing undated work.
- Omit month and week navigation, search and quick task title.

### `flow.milestones` at `/flow/milestones`

Source `features/milestones/Milestones.tsx`, `features/milestones/MilestoneCard.tsx`.

- `flow.milestones.delete` (2,3) effect on linked tasks.
- Omit per-card markers. Explain progress in the page topic. Omit target date, project picker, creation link, title and individual cards.

### `flow.cycles` at `/flow/cycles`

Source `features/cycles/Cycles.tsx`, `features/cycles/CycleProgress.tsx`, `features/cycles/VelocityChart.tsx`.

- `flow.cycles.velocity` (1,4) committed versus completed units.
- `flow.cycles.dates` (4) cycle range.
- Omit project selector, active and upcoming lists, creation shortcut.

### `flow.cycle` at `/flow/cycles/$cycleId`

Source `features/cycles/CycleDetail.tsx`, `shared/components/BurndownChart.tsx`, `features/projects/backlog/CycleDialogs.tsx`.

- `flow.cycle.burndown` (1,4) remaining work and scope changes.
- `flow.cycle.carry` (1,2) previous and next cycle.
- `flow.cycle.delete` (2,3) effect on work.
- Omit backlog shortcut, edit title and repeated task rows.

### `flow.views` at `/flow/views`

Source `features/views/Views.tsx`, `shared/filters/FilterBar.tsx`, `shared/filters/FilterPopover.tsx`.

- `flow.views.filters` (2,4) automatic saving versus temporary search.
- Omit clear, search, project and milestone selectors, individual view icons. Cover sharing in the page topic.

### `flow.roadmap` at `/flow/roadmap`

Source `features/roadmap/Roadmap.tsx`.

- Omit date and task counts and project links.

### `flow.insights` at `/flow/insights`

Source `features/insights/Insights.tsx`, `shared/components/BurndownChart.tsx`.

- `flow.insights.metrics` (1,5) cycle time versus throughput.
- Omit charts, time rows and no-data link.

### `flow.team` at `/flow/team`

Source `features/team/Team.tsx`.

- Omit member cards, counts and navigation.

### `flow.triage` at `/flow/triage`

Source `features/triage/Triage.tsx`.

- Omit task rows and empty link. Explain entry criteria in the page topic.

### `flow.archive` at `/flow/archive`

Source `features/archive/Archive.tsx`.

- Omit row restore controls. Explain restoration in the page topic.

### `flow.inbox` at `/flow/inbox`

Source `features/inbox/Inbox.tsx`.

- `flow.inbox.read` (2,3) mark all read.
- Omit unread count and individual notifications.

### `flow.time` at `/flow/time`

Source `features/time/MyDay.tsx`, `features/time/AddHours.tsx`.

- `flow.time.hours` (2,4) logging against a task.
- `flow.time.undo` (3) removing a saved entry on success.
- Omit week navigation, date, notes, copy note and retry.

### `flow.leave` at `/flow/leave`

Source `features/leave/LeaveScreen.tsx`, `features/leave/RequestLeaveDialog.tsx`.

- `flow.leave.balances` (1,5) pending versus used leave.
- `flow.leave.request` (2,4) leave type and request dates.
- Omit notes, date navigation, status rows and empty states.

### `flow.team-time` at `/flow/time/team`

Source `features/time/TeamView.tsx`, `features/time/PlannedWorkload.tsx`.

- `flow.team-time.unaccounted` (1,5) logged versus attendance time.
- `flow.team-time.planned` (1,4) weekly workload.
- Omit week picker, person rows and daily cells.

### `flow.reports` at `/flow/time/reports`

Source `features/time/TimeReports.tsx`.

- `flow.reports.totals` (1,5) clocked, logged and unaccounted hours.
- Omit date range, table rows and empty list.

### `flow.directory` at `/flow/directory`

Source `features/directory/DirectoryScreen.tsx`.

- Omit department and name search, HR settings shortcut and retry.

### `flow.presence` at `/flow/presence`

Source `features/presence/PresenceScreen.tsx`.

- Omit search, person rows and refresh. Explain attendance states in page topic.

### `flow.settings` at `/settings/flow`

Source `features/settings/FlowSettings.tsx`, `features/settings/ProjectLevels.tsx`, `features/settings/sections/AccountsSection.tsx`, `features/settings/sections/SidebarSettingsSection.tsx`, `features/settings/sections/LabelsSection.tsx`, `features/settings/sections/StatusTemplateSection.tsx`, `features/settings/sections/BinSection.tsx`.

- `flow.settings.notifications` (2,5) project overrides and shared settings.
- `flow.settings.accounts` (2) linking a personal account.
- `flow.settings.sidebar` (3) reset and groups.
- `flow.settings.labels` (2,3) shared changes.
- `flow.settings.statuses` (2,5) templates versus existing projects.
- `flow.settings.life` (4) local quiet hours reminder and digest preference without scheduled delivery.
- `flow.settings.bin` (2,3) restoring projects and the risk of partial deletion when purging several projects.
- Omit a separate settings header when only a section is rendered. Use the page topic for appearance and shortcuts. Omit shortcut list, label colour, row icons, checkboxes, move controls and link text.

### `flow.time-settings` at `/settings/flow?section=time`

Source `features/settings/sections/TimeSection.tsx`, `features/settings/sections/WorkTypesSection.tsx`.

- `flow.time-settings.targets` (4,5) daily targets and overtime.
- `flow.time-settings.rounding` (2,4) time entry increments.
- `flow.time-settings.attendance` (2) attendance columns in reports.
- `flow.time-settings.types` (1,2) business work types and archiving.
- Omit week start, day names and individual remove buttons.
