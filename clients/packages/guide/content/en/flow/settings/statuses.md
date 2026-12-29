---
title: Status template
summary: Set the starting columns for new projects.
sources:
  - clients/app/src/modules/flow/features/settings/FlowSettings.tsx
  - clients/app/src/modules/flow/features/settings/ProjectLevels.tsx
  - clients/app/src/modules/flow/features/settings/sections/AccountsSection.tsx
  - clients/app/src/modules/flow/features/settings/sections/BinSection.tsx
  - clients/app/src/modules/flow/features/settings/sections/SidebarSettingsSection.tsx
  - clients/app/src/modules/flow/features/settings/sections/LabelsSection.tsx
  - clients/app/src/modules/flow/features/settings/sections/StatusTemplateSection.tsx
  - clients/app/src/modules/flow/shared/lib/lifePreferences.ts
  - clients/app/src/modules/flow/layouts/FlowLayout.tsx
  - services/onion/contexts/flow-workspaces/src/infrastructure/projects.rs
  - services/onion/contexts/flow-workspaces/src/infrastructure/labels.rs
  - services/onion/contexts/flow-workspaces/src/infrastructure/statuses.rs
  - services/onion/contexts/flow-workspaces/src/api/statuses.rs
---

Saving the template changes the statuses that new projects start with. Existing boards keep their columns. To change just one board, edit its columns in the project.
