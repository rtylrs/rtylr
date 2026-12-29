---
title: Deactivate a location
summary: Take this location off the business-wide setup list.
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

Deactivating a location removes it from the business-wide list used during setup. Existing assignments remain in place. Reactivate the location when you want to offer it for setup again.
