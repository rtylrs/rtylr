---
title: GitHub connection
summary: Link a GitHub App installation to this business.
sources:
  - clients/app/src/features/extensions/Extensions.tsx
  - clients/app/src/features/extensions/GitHubConnection.tsx
  - services/onion/contexts/flow-workspaces/src/application/github.rs
  - services/onion/contexts/integrations/src/api.rs
  - services/onion/contexts/organization-addons/src/api.rs
  - services/onion/contexts/organization-addons/src/application.rs
  - services/onion/contexts/flow-workspaces/src/infrastructure/github.rs
---

Follow the installation steps on GitHub and return to the extensions page to check the connection. Disconnecting removes the business link and attempts to remove the installation on GitHub. Check GitHub separately if you need to confirm whether the installation is still there. Disconnecting also clears repository selections for every project in this business.
