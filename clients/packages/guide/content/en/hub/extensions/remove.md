---
title: Remove an extension
summary: Removing a feature and disconnecting a service have different effects.
sources:
  - clients/app/src/features/extensions/Extensions.tsx
  - clients/app/src/features/extensions/GitHubConnection.tsx
  - services/onion/contexts/flow-workspaces/src/application/github.rs
  - services/onion/contexts/integrations/src/api.rs
  - services/onion/contexts/organization-addons/src/api.rs
  - services/onion/contexts/organization-addons/src/application.rs
---

Check the name in the dialog and enter it as shown to confirm removal. Removing a feature changes what is available in this business. Disconnecting an integration removes the connection to another service. Check whether your team relies on it before confirming.
