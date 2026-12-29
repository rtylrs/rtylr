---
title: Locations
summary: Manage the business sites used by your point of sale.
sections:
  - stock
  - status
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

Use a location for a site within this business. Check the name and active status before assigning staff or setting up tills. Where stock settings are available, check the warehouse as well. Two locations can have different stock sources.
