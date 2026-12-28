---
title: Email action
summary: An email action needs a subject, a message and a customer email address.
sources:
  - clients/app/src/features/automations/Automations.tsx
  - clients/app/src/features/automations/AutomationBuilder.tsx
  - services/onion/contexts/automations/src/api.rs
  - services/onion/contexts/automations/src/domain.rs
  - services/onion/contexts/automations/src/infrastructure.rs
  - services/onion/contexts/automations/src/infrastructure/runs.rs
---

Enter a subject and message for each email action. The workflow looks up the customer attached to the event and uses the email address on that customer’s record. If the event has no customer or the customer has no email address, the action cannot send the message.
