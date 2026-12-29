---
title: AI allocation
summary: Choose whether the team shares one pool or uses individual allowances.
sources:
  - clients/app/src/features/settings/Settings/components/AiUsage.tsx
  - clients/app/src/shared/hooks/queries/useAiQuota.ts
  - services/onion/contexts/aiquota/src/api.rs
  - services/onion/contexts/aiquota/src/application.rs
---

With a shared pool, everyone draws from the same monthly allowance. With individual allocation, the team allowance is divided evenly by the number of seats and usage is counted per person. If you can change the allocation, selecting another mode sends the change for the business immediately.
