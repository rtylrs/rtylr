---
title: Visibility and order
summary: Hide a section to keep it for later.
sources:
  - clients/app/src/modules/recruit/routes.tsx
  - clients/app/src/modules/recruit/router.tsx
  - clients/app/src/modules/recruit/shared/hooks/queries/useAdmin.ts
  - clients/app/src/modules/recruit/shared/lib/clients.ts
  - clients/app/src/modules/recruit/shared/hooks/useRecruitPermission.ts
  - clients/app/src/modules/recruit/features/admin/SectionsAdmin.tsx
  - clients/app/src/modules/recruit/templates/shared/Sections.tsx
  - services/onion/contexts/recruit-careers/src/api.rs
  - services/onion/contexts/recruit-careers/src/domain.rs
  - services/onion/contexts/recruit-careers/src/application.rs
  - services/onion/contexts/recruit-careers/src/infrastructure.rs
---

The visibility control sends a change straight away. Dragging a section into a new position also submits the new order. Save any edits to the content separately and check the public page to make sure the visible sections appear in the order you intended.
