---
title: Delete a milestone
summary: Check which tasks are linked before deleting the milestone.
sources:
  - clients/app/src/modules/flow/features/milestones/Milestones.tsx
  - clients/app/src/modules/flow/features/milestones/MilestoneCard.tsx
  - services/onion/contexts/flow-workspaces/src/infrastructure/milestones.rs
  - services/onion/contexts/flow-workspaces/src/infrastructure/task_create.rs
---

Deletion removes the milestone and its links to tasks. The tasks stay in their project. Creating another milestone with the same name won’t restore the links.
