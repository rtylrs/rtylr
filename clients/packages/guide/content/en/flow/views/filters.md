---
title: Saved filters
summary: Changing or clearing filters updates the selected view.
sources:
  - clients/app/src/modules/flow/features/views/Views.tsx
  - clients/app/src/modules/flow/features/views/useViews.ts
  - clients/app/src/modules/flow/shared/filters/viewFilters.ts
  - services/onion/contexts/flow-workspaces/src/api/views.rs
  - services/onion/contexts/flow-workspaces/src/infrastructure/views.rs
---

Filter changes save automatically. If you change one of your shared views, other people can see the new filters too. Use the search box to narrow the results temporarily. The view won’t remember your search text.
