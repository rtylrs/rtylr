---
title: Custom domain
summary: Connect a domain you control to your public menu.
sections:
  - host
  - verify
  - routing
  - remove
sources:
  - clients/app/src/features/settings/Settings/components/Domain/Domain.tsx
  - clients/app/src/shared/hooks/queries/useBusiness.ts
  - services/onion/contexts/hub-admin/src/config/api.rs
  - services/onion/contexts/hub-admin/src/config/service.rs
  - services/onion/contexts/hub-admin/src/config/repo.rs
---

Check the current public menu address first. To use your own domain, register the host and follow the DNS instructions shown for it. Verification and routing use different records. You need access to the DNS settings for the domain to complete both steps.
