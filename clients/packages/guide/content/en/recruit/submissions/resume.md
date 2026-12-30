---
title: Opening a résumé
summary: Viewing candidate details and opening a résumé require different access.
sources:
  - clients/app/src/modules/recruit/routes.tsx
  - clients/app/src/modules/recruit/router.tsx
  - clients/app/src/modules/recruit/shared/hooks/queries/useAdmin.ts
  - clients/app/src/modules/recruit/shared/lib/clients.ts
  - clients/app/src/modules/recruit/shared/hooks/useRecruitPermission.ts
  - clients/app/src/modules/recruit/features/admin/SubmissionsAdmin.tsx
  - services/onion/contexts/recruit-careers/src/api.rs
  - services/onion/contexts/recruit-careers/src/domain.rs
  - services/onion/contexts/recruit-careers/src/application.rs
  - services/onion/contexts/recruit-careers/src/infrastructure.rs
---

Keep the link private. Anyone with the link to an uploaded résumé can open it for up to an hour. Some candidates provide their own links, which may last longer. The résumé button appears when a file is listed and you have permission to view sensitive candidate information. It requests a link and opens it in a new tab. If nothing opens, check for an error and see whether your browser blocked the tab.
