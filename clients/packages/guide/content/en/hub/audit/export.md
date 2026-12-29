---
title: Export a page
summary: The CSV contains only matching entries from the current page.
sources:
  - clients/app/src/features/activity/Audit.tsx
  - clients/app/src/shared/hooks/queries/useActivity.ts
  - services/onion/contexts/activity/src/api.rs
---

Check the page number, search text and severity filter before exporting. The file includes the entries that match on this page. To collect entries from several pages, export each page separately. Changing or clearing a filter takes you back to page one. Return to the page you want before exporting.
