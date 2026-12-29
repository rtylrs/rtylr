---
title: Activate a feature
summary: Check whether the feature is free or has a price before confirming.
sources:
  - clients/app/src/features/extensions/Extensions.tsx
  - clients/app/src/features/extensions/GitHubConnection.tsx
  - services/onion/contexts/flow-workspaces/src/application/github.rs
  - services/onion/contexts/integrations/src/api.rs
  - services/onion/contexts/organization-addons/src/api.rs
  - services/onion/contexts/organization-addons/src/application.rs
---

Review the feature name and monthly list price. A paid feature requires an existing active entitlement. Feature changes are unavailable during a trial or until subscription information is ready. If the information could not load, check the subscription details again before trying to activate a paid feature.
