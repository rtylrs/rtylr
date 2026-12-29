---
title: Task templates
summary: Set a starting description in the New task form.
sources:
  - clients/app/src/modules/flow/features/projects/ProjectSettings.tsx
  - clients/app/src/modules/flow/features/projects/components/ProjectVisibilityField.tsx
  - clients/app/src/modules/flow/features/projects/components/ProjectDeveloperModeField.tsx
  - clients/app/src/modules/flow/features/projects/components/ProjectPointsScaleField.tsx
  - clients/app/src/modules/flow/features/projects/components/ProjectTemplatesSettings.tsx
  - clients/app/src/modules/flow/features/projects/components/ProjectRepositoriesPanel.tsx
  - clients/app/src/modules/flow/features/projects/components/AddProjectMemberDialog.tsx
  - clients/app/src/modules/flow/features/tasks/TaskDetail.tsx
  - clients/app/src/modules/flow/shared/lib/currentUser.ts
  - clients/app/src/modules/flow/shared/lib/storyPoints.ts
  - clients/app/src/modules/flow/shared/lib/taskTemplates.ts
  - clients/app/src/modules/flow/shared/components/QuickCreate.tsx
  - services/onion/contexts/flow-workspaces/src/api/projects.rs
  - services/onion/contexts/flow-workspaces/src/infrastructure/projects.rs
  - services/onion/contexts/flow-workspaces/src/infrastructure/people.rs
  - services/onion/contexts/flow-workspaces/src/api/project_members.rs
  - services/onion/contexts/flow-workspaces/src/infrastructure/project_members.rs
  - services/onion/contexts/flow-workspaces/src/api/task_templates.rs
  - services/onion/contexts/flow-workspaces/src/infrastructure/task_templates.rs
  - services/onion/contexts/flow-workspaces/src/api/github.rs
  - services/onion/contexts/flow-workspaces/src/application/github.rs
  - clients/app/src/modules/flow/features/calendar/Calendar.tsx
---

In New task, select a type before writing your description to use its project template, if available. Tasks created from the calendar do not use templates. Existing tasks keep their descriptions. Removing the project’s bug template restores the built-in bug description.
