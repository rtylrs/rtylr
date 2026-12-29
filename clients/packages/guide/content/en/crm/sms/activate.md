---
title: Activating an SMS campaign
summary: Saving and activation happen separately.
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

The editor saves the campaign first and then requests active status. If activation fails, check the campaign list before creating another copy. A saved campaign can remain there even after an error. Active status does not mean that a text message has been delivered.
