---
title: SMS campaign
summary: Saving or activating a campaign does not deliver a text message.
sections:
  - message
  - audience
  - activate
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

Use this editor to prepare a text message and choose its audience. Save a draft to return to it later. The activation option also changes the status of the saved campaign. Neither action sends text messages to the people shown in the preview.
