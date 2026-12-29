---
title: Saving a template
summary: Choose the channel before writing the message.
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

Give the template a name and include a message. The category you enter is not preserved when the template reloads. Do not rely on it to find the template. Only email templates save a subject line. Saving creates a reusable template. It does not choose customers, start a campaign or send the message.
