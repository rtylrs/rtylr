# Insights guide inventory

Checked the English explanations against `origin/main` at `40f665b647d6df95c5b5e65ad9aca37f16e62390`.

Sources are under clients/app/src/modules/insights/features. Each page gets help beside its heading. Numbers refer to the five marker criteria in plan 4. Keep controls under their existing permissions. No separate markers on navigation, individual rows, save, cancel or retry.

| Page and source | Extra topics | Covered together or omitted |
| --- | --- | --- |
| dashboard dashboard/Dashboard | comparison (4,5) change and prior period, pipeline (1,5) when sales are present, deals versus recurring revenue | Visible metrics and project progress, sparkline, empty view |
| revenue revenue/Revenue | comparison (4,5) previous period and difference, sources (1,4) revenue by app | Total and trend |
| customers customers/Customers | lifetime (1,4) LTV, churn (1,4) inactive customers | Top list and counts |
| products products/Products | margin (1,4) margin bands, slow (1,4) slow movers | SKU counts, availability, best sellers and category mix |
| operations operations/Operations | utilization (1,4) hours, shifts (4,5) completion and no shows | Headcount and leave |
| financial financial/Financial | aging (1,4) invoice age, cash (1,5) cash flow | Expenses |
| register register/Register and sections | range (4) location and dates, cash (1,4) grouping and missing base values, drawer (1,4) excluded counts and differences, waste (4,5) estimates versus missing costs, history (4,5) location and corrections, export (2,4) CSV scope | Presets, paging and retries |
| reports reports/Reports | export (2,5) export versus generation, generate (2,5) result of generation | Template list |
| projects projects/ProjectDashboardPage | picker (4,5) private projects and scope, invoices (1,5) outstanding and overdue amounts when available | Both routes share a heading and dashboard, including empty state |
| settings settings/Settings | currency (4,5) default currency, fiscal (4) start month and day, timezone (4) time zone format, remove (2,3) deleting a schedule | Read only state and schedule list |
