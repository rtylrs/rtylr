---
title: Confirming an email send
summary: Do not confirm a segment-only email, even if the preview count looks right.
sources:
  - clients/app/src/modules/crm/routes.tsx
  - clients/app/src/modules/crm/shared/lib/clients.ts
  - clients/packages/api/src/client.ts
  - clients/app/src/modules/crm/features/campaigns/Campaigns.tsx
  - clients/app/src/modules/crm/features/campaigns/EmailCampaign.tsx
  - clients/app/src/modules/crm/features/campaigns/SMSCampaign.tsx
  - clients/app/src/modules/crm/features/campaigns/CampaignDetail.tsx
  - clients/app/src/modules/crm/features/campaigns/SendCampaignModal.tsx
  - clients/app/src/modules/crm/features/campaigns/campaignActions.ts
  - clients/app/src/modules/crm/shared/hooks/queries/useCampaigns.ts
  - clients/app/src/modules/crm/shared/components/crm.tsx
  - clients/app/src/modules/crm/shared/services/crmApi.ts
  - clients/app/src/modules/crm/shared/schemas/campaigns.ts
  - services/onion/contexts/crm-campaigns/src/api.rs
  - services/onion/contexts/crm-campaigns/src/application.rs
  - services/onion/contexts/crm-campaigns/src/infrastructure.rs
  - services/onion/contexts/crm-campaigns/src/domain/delivery.rs
  - services/onion/contexts/crm-campaigns/src/api/legacy.rs
  - services/onion/contexts/crm-campaigns/src/api/delivery.rs
---

Do not confirm if you only want to reach a segment. The saved campaign can lose that selection and reach all eligible customers. Confirmation can queue emails immediately. Sending requires a subject, message and business postal address. Check the queued count. A campaign can be marked as sent even if only some emails were queued.
