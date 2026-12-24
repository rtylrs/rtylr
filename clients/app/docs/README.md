# rtylr docs

Architecture docs and reference. Per the root `CLAUDE.md`, this folder is the
authoritative reference for the team: update it when you change an
architectural or pattern-level thing.

## Patterns and reference

| Document                                             | What it covers                                                                                                                                                    |
| ---------------------------------------------------- | ----------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| [flow-time-tracking.md](flow-time-tracking.md)       | Flow's time tracking, and the worked example of the difference between an endpoint existing and a field existing. Its gap-table format is reused when documenting endpoint gaps. |
| [routing-search-params.md](routing-search-params.md) | TanStack Router `validateSearch` and path params, and the three rules that have each already caused a defect.                                                     |
