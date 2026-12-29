---
title: Recipient preview
summary: The sample names do not verify the selected segment.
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

The preview shows up to five customers with SMS consent from the first 100 customers requested. Changing the segment does not filter that sample, and saving can lose the selected segment. A name in the preview does not prove that the customer belongs to the chosen segment or will receive a message.
