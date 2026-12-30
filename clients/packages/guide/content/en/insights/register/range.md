---
title: Dates and location
summary: Use the time zone shown with the filters.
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

Both dates are included. The end date must be on or after the start date. Choose one location to narrow the results. When checking activity around midnight, use the time zone shown on the page to decide which day to open.
