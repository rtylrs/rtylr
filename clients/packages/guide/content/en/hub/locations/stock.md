---
title: Stock source
summary: Check which warehouse supplies stock for POS sales.
sources:
  - clients/app/src/features/settings/Settings/components/Locations/Locations.tsx
  - services/onion/contexts/erp-stock-transfers/src/infrastructure/pos.rs
  - services/onion/contexts/pos-access/src/api.rs
  - services/onion/contexts/pos-access/src/infrastructure.rs
  - services/onion/contexts/pos-locations/src/api.rs
  - services/onion/contexts/pos-locations/src/application.rs
  - services/onion/contexts/pos-locations/src/infrastructure.rs
  - clients/app/src/locales/en/settings.json
---

Automatic selection looks for a unique active warehouse with the location’s name. It can fall back to the default or only active warehouse. Check the stock source and choose a specific warehouse if needed. If none is found, stock stays local to POS.
