---
title: Drawer differences
summary: Compare excess cash and shortages at closing.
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

A drawer opened before the start date is excluded from the open drawer count, even if it is still open. The net difference subtracts the shortage from the excess for each currency. A zero net amount can hide differences in opposite directions. Review the breakdown by cashier and check the exclusions. Open sessions and missing counts cannot give a final difference.
