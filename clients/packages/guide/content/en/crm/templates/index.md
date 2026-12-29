---
title: Message templates
summary: Duplicate a template to change a copy. Use an email template to start a campaign.
sections:
  - create
sources:
  - clients/app/src/modules/crm/routes.tsx
  - clients/app/src/modules/crm/shared/lib/clients.ts
  - clients/packages/api/src/client.ts
  - clients/app/src/modules/crm/features/templates/Templates.tsx
  - clients/app/src/modules/crm/shared/hooks/queries/useTemplates.ts
  - clients/app/src/modules/crm/shared/schemas/templates.ts
  - clients/app/src/modules/crm/shared/services/crmApi.ts
  - services/onion/contexts/crm-templates/src/api.rs
  - services/onion/contexts/crm-templates/src/application.rs
  - services/onion/contexts/crm-templates/src/infrastructure.rs
---

Duplicating opens a form with the existing content and a new name. You can change the copy before saving. For email templates, you can also start a campaign with the subject and message already filled in. Neither option sends a message.
