---
title: Delete a segment
summary: Deleting a segment removes the group and its rules.
sources:
  - clients/app/src/modules/crm/routes.tsx
  - clients/app/src/modules/crm/shared/lib/clients.ts
  - clients/packages/api/src/client.ts
  - clients/app/src/modules/crm/features/segments/Segments.tsx
  - clients/app/src/modules/crm/shared/hooks/queries/useSegments.ts
  - clients/app/src/modules/crm/shared/schemas/segments.ts
  - clients/app/src/modules/crm/shared/lib/segmentRules.ts
  - clients/app/src/modules/crm/shared/components/crm.tsx
  - clients/app/src/modules/crm/features/campaigns/Campaigns.tsx
  - clients/app/src/modules/crm/features/campaigns/EmailCampaign.tsx
  - clients/app/src/modules/crm/shared/hooks/queries/useCampaigns.ts
  - clients/app/src/modules/crm/shared/services/crmApi.ts
  - services/onion/contexts/crm-segments/src/api.rs
  - services/onion/contexts/crm-segments/src/application.rs
  - services/onion/contexts/crm-segments/src/infrastructure.rs
  - services/onion/contexts/crm-campaigns/src/api.rs
  - services/onion/contexts/crm-campaigns/src/application.rs
  - services/onion/contexts/crm-campaigns/src/infrastructure.rs
---

Check whether any campaigns rely on this segment before confirming. The customer profiles stay in place. There is no undo here. Deleting a group does not cancel messages already queued for delivery.
