---
title: Mention people in comments
summary: Choose the audience before posting a comment.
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

Type @ and choose a name. This selects whom to alert and leaves the comment visible to other readers. A project or group mention can notify several people. Only people who can read the task are eligible. People who muted the project won’t receive this mention notification.
