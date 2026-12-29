---
title: Audit log
summary: Review recorded activity in this business one page at a time.
sections:
  - export
sources:
  - clients/app/src/features/activity/Audit.tsx
  - clients/app/src/shared/hooks/queries/useActivity.ts
  - services/onion/contexts/activity/src/api.rs
---

Search by the person, action or target and use severity to narrow the entries on the current page. Changing either filter takes you back to the first page. Severity is based on the action recorded. If a page has no matches, check other pages before concluding that the activity is missing.
