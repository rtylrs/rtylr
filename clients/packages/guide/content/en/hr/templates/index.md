---
title: Checklist templates
summary: A template is separate from an employee’s checklist.
sections:
  - trigger
sources:
  - clients/app/src/modules/hr/shared/hooks/queries/useOnboarding.ts
  - services/onion/contexts/hr-onboarding/src/api.rs
  - services/onion/contexts/hr-onboarding/src/domain.rs
  - services/onion/contexts/hr-onboarding/src/application.rs
  - services/onion/contexts/hr-onboarding/src/infrastructure.rs
  - clients/app/src/modules/hr/features/onboarding/ChecklistTemplates.tsx
---

This form saves the template name and the event it is for. It has no fields for adding tasks or assigning the template to an employee. Check the item count before relying on a template.
