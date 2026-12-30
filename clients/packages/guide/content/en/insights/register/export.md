---
title: Exporting register history
summary: Check the filters before exporting or printing up to 5,000 of the newest matching entries.
sources:
  - clients/app/src/modules/insights/routes.tsx
  - clients/app/src/modules/insights/features/register/Register.tsx
  - clients/app/src/modules/insights/shared/hooks/queries/useInsightsRegister.ts
  - clients/app/src/modules/insights/shared/utils/dateRange.ts
  - clients/app/src/modules/insights/features/register/CashOutSection.tsx
  - clients/app/src/modules/insights/features/register/DrawerDifferencesSection.tsx
  - clients/app/src/features/activity/till/TillHistory.tsx
  - clients/app/src/features/activity/till/search.ts
  - clients/app/src/features/activity/till/historyPages.ts
  - clients/app/src/features/activity/till/exportReport.ts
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

The CSV and printout can contain more entries than you see on screen. They can include names, notes, reasons and corrections. If the report says older entries were omitted, narrow the date range. Share it only with people who need these details.
