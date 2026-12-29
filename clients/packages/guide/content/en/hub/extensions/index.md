---
title: Extensions
summary: Add business features or connect another service.
sections:
  - github
  - activate
  - remove
sources:
  - clients/app/src/features/extensions/Extensions.tsx
  - clients/app/src/features/extensions/GitHubConnection.tsx
  - services/onion/contexts/flow-workspaces/src/application/github.rs
  - services/onion/contexts/integrations/src/api.rs
  - services/onion/contexts/organization-addons/src/api.rs
  - services/onion/contexts/organization-addons/src/application.rs
---

Check whether the item is a feature or an integration. Activating a feature opens a confirmation where you can review its details. For integrations other than GitHub, the connect button sends the request immediately. GitHub has a separate installation process.
