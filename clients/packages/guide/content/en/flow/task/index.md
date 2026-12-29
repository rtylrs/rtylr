---
title: Task details
summary: Check who has access before assigning the task.
sections:
  - hierarchy
  - relations
  - follow
  - pin
  - development
  - time
  - estimate
  - mentions
  - call
  - delete
sources:
  - clients/app/src/modules/flow/features/tasks/TaskDetail.tsx
  - clients/app/src/modules/flow/features/tasks/components/TaskHierarchyFields.tsx
  - clients/app/src/modules/flow/features/tasks/components/RelationsSection.tsx
  - clients/app/src/modules/flow/features/tasks/components/DevelopmentSection.tsx
  - clients/app/src/modules/flow/features/tasks/components/TimePanel.tsx
  - clients/app/src/modules/flow/features/tasks/components/FollowButton.tsx
  - clients/app/src/modules/flow/shared/components/CommentInput.tsx
  - clients/app/src/modules/flow/shared/components/EffortPicker.tsx
  - clients/app/src/modules/flow/shared/stores/timeSettingsStore.ts
  - clients/app/src/modules/flow/shared/lib/crmTask.ts
  - clients/app/src/modules/crm/features/sales/data/finishedCalls.ts
  - services/onion/contexts/flow-workspaces/src/api/hierarchy.rs
  - services/onion/contexts/flow-workspaces/src/api/follows.rs
  - services/onion/contexts/flow-workspaces/src/api/relations.rs
  - services/onion/contexts/flow-workspaces/src/infrastructure/hierarchy.rs
  - services/onion/contexts/flow-workspaces/src/infrastructure/task_create.rs
  - services/onion/contexts/flow-workspaces/src/infrastructure/task_update.rs
  - services/onion/contexts/flow-workspaces/src/infrastructure/task_events.rs
  - services/onion/contexts/flow-workspaces/src/infrastructure/relations.rs
  - services/onion/contexts/flow-workspaces/src/application/comments.rs
  - services/onion/contexts/flow-workspaces/src/domain/hierarchy.rs
  - services/onion/crates/follow-ups/src/work.rs
  - services/onion/crates/follow-ups/src/lib.rs
  - services/onion/contexts/flow-workspaces/src/infrastructure/comments.rs
  - clients/app/src/modules/flow/features/focus-today/FocusToday.tsx
  - clients/app/src/modules/flow/shared/services/flowApi.ts
  - clients/app/src/modules/flow/shared/lib/effortPresets.ts
---

Assigning a task to someone outside its project can add them as a project member. For a linked CRM follow-up, edits to the title, due date and assignee also update CRM. If it’s an open CRM follow-up, finish or cancel the follow-up before archiving.
