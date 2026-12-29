---
title: Sidebar layout
summary: Check your custom groups and links before resetting.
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
---

Resetting immediately replaces your layout with the default groups and links. Save any addresses you want to keep first. Removing a project shortcut from the sidebar leaves the project in place.
