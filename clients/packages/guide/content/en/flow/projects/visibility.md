---
title: Project visibility
summary: Choose whether colleagues can see project details on your profile.
sources:
  - clients/app/src/modules/flow/features/projects-v2/AllProjects.tsx
  - clients/app/src/modules/flow/features/projects-v2/useAllProjects.ts
  - clients/app/src/modules/flow/layouts/FlowLayout.tsx
  - clients/app/src/modules/flow/features/projects/ProjectViewTabs.tsx
  - clients/app/src/modules/flow/features/projects/ProjectSettings.tsx
  - clients/app/src/modules/flow/features/projects/components/ProjectDeveloperModeField.tsx
  - clients/app/src/modules/flow/features/tasks/TaskDetail.tsx
  - services/onion/contexts/flow-workspaces/src/api/projects.rs
  - services/onion/contexts/flow-workspaces/src/infrastructure/projects.rs
  - services/onion/contexts/flow-workspaces/src/infrastructure/people.rs
  - services/onion/contexts/flow-workspaces/src/api.rs
---

Public makes the project name, description and task counts available to colleagues through the creator’s profile. Choose private to leave it off that list. Check project membership and permissions separately to see who can work on tasks.
