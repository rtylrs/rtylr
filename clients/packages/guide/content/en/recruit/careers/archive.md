---
title: Archiving a role
summary: Archiving removes a role from the active list and the public site.
sources:
  - clients/app/src/modules/recruit/routes.tsx
  - clients/app/src/modules/recruit/router.tsx
  - clients/app/src/modules/recruit/shared/hooks/queries/useAdmin.ts
  - clients/app/src/modules/recruit/shared/lib/clients.ts
  - clients/app/src/modules/recruit/shared/hooks/useRecruitPermission.ts
  - clients/app/src/modules/recruit/features/admin/CareersAdmin.tsx
  - clients/app/src/modules/recruit/features/public/CareersIndex.tsx
  - services/onion/contexts/recruit-careers/src/api.rs
  - services/onion/contexts/recruit-careers/src/domain.rs
  - services/onion/contexts/recruit-careers/src/application.rs
  - services/onion/contexts/recruit-careers/src/infrastructure.rs
---

Check applications separately before confirming. If you can view candidates, the warning counts open applications among the latest 100 across roles. It can miss older ones. Archiving makes the role inactive and unpublished. It does not delete applications. There is no restore action here.
