# Recruit guide inventory

Checked the English explanations against `origin/main` at `40f665b647d6df95c5b5e65ad9aca37f16e62390`.

Sources are under clients/app/src/modules/recruit/features/admin. Each page gets help beside its heading. Numbers refer to the five marker criteria in plan 4. Keep controls under their existing permissions. No separate markers on navigation, individual rows, save, cancel or retry.

| Page and source | Extra topics | Covered together or omitted |
| --- | --- | --- |
| careers CareersAdmin | archive (2,3) effect on role and candidates | Counts, public link, create and edit, empty list |
| role CareerEditor and FormFieldsEditor | slug (2,4) public URL, pay (4) range and currency, publish (2,5) draft versus live, questions (2,4) editing an existing role, immediate changes to options and required answers, remove (2,3) removing a question | New and edit share the editor. Title, department, location, work mode, seniority, description and requirements |
| submissions SubmissionsAdmin | resume (2,4) access and opening, status (2,3) hiring and reversing it | Filter, pages, empty list and cover letter |
| sections SectionsAdmin | kind (4,5) section type and fields, media (2,4) video and photo links, visibility (2,5) hiding and ordering, delete (2,3) deletion | Body, attribution, links, perks, values, FAQ and empty list |
| settings CustomizationAdmin | slug (2,4) public site address, header (2,4) header markup, palette (3,5) choosing a template and resetting colors, media (2,4) uploaded and shared images, search (2,5) social versus search preview, legal (2,4) policy links and applicant consent, analytics (2,4) IDs, alerts (2,5) notification inbox | Brand text, fonts, tabs and preview |
