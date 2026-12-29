---
title: Shared labels
summary: Choose a name other people can recognize.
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
  - services/onion/contexts/flow-workspaces/src/api/labels.rs
---

Every project in the business draws from the same list of labels. To stop using a label on just one task, remove it from that task. Deleting it here affects the whole business.
