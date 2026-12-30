---
title: Register history
summary: Open Till History for the report dates and selected location.
sources:
  - clients/app/src/modules/insights/routes.tsx
  - clients/app/src/modules/insights/features/register/Register.tsx
  - clients/app/src/modules/insights/shared/hooks/queries/useInsightsRegister.ts
  - clients/app/src/modules/insights/shared/utils/dateRange.ts
  - clients/app/src/modules/insights/features/register/CashOutSection.tsx
  - clients/app/src/modules/insights/features/register/DrawerDifferencesSection.tsx
  - clients/app/src/features/activity/till/TillHistory.tsx
  - clients/app/src/features/activity/till/search.ts
  - clients/app/src/modules/insights/features/register/WasteCostSection.tsx
  - clients/app/src/modules/insights/features/register/registerDateRange.ts
  - services/onion/contexts/insights/src/api.rs
  - services/onion/contexts/insights/src/domain.rs
  - services/onion/contexts/insights/src/infrastructure.rs
  - services/onion/contexts/insights/src/api/register.rs
  - services/onion/contexts/insights/src/domain/register.rs
  - services/onion/contexts/insights/src/infrastructure/register.rs
  - services/onion/contexts/insights/src/infrastructure/register/waste.rs
  - services/onion/contexts/insights/src/domain/register/waste.rs
  - services/onion/contexts/pos-audit/src/api.rs
  - services/onion/contexts/pos-audit/src/application.rs
  - services/onion/contexts/pos-audit/src/infrastructure.rs
---

The link opens Till History with the report dates and any location you selected. You can only view locations you have access to. Check the filters there before you export or print.
