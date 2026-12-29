# CRM guide inventory

Checked the English explanations against `origin/main` at `13414ccd483a75b1f1aa94708aae78537098097f`.

Routes come from clients/app/src/modules/crm/routes.tsx and features/settings/settingsRoutes.tsx. Sources below are relative to modules/crm/features. Each page gets a marker at its heading. The first token is the page key under crm. Other markers append the indicated suffix. Numbers refer to the five inclusion reasons in the guide plan.

Keep markers with the control and its access check. Cover repeated actions once at their heading or in the shared dialog. Empty states reuse the relevant create or retry path. Plain contact fields, notes, filters with self-explanatory names, navigation, paging, save, cancel and close have no separate markers.

| Page and source | Extra topics | Covered together or omitted |
| --- | --- | --- |
| dashboard dashboard/Dashboard, ActivityChart, BarList | window (4,5) time range and representative, conversion (1,4) win rate and value, calls (1,5) reached and follow ups | Pipeline, closed deals, acquisition and empty data on page |
| customers customers/Customers | export (2,5) CSV scope, tags (2,3) bulk assignment and selection | Search, loaded count, profile links and selection on page |
| customer customers/CustomerProfile and EditCustomerModal | export (2,5) customer data download, delete (3) confirmation, points (2,4) award versus deduct, consent (2,5) changes in edit dialog, balance (1,5) positive outstanding versus spend | Timeline, tags, loyalty status, notes, edit contact details, ticket count. Merge opens its own page |
| new-customer customers/CreateCustomer | consent (2,5) email, SMS and marketing | Contact fields and steps on page |
| customer-import customers/ImportCustomers | mapping (4) column requirements, duplicates (3,5) deduplication, submit (2,3) partial results | File selection and preview on page |
| merge customers/MergeCustomers | primary (3,5) which record survives, confirm (2,3) related data | Preview, spend and points covered on page |
| loyalty loyalty/Loyalty | enable (2) program switch, earn (4) points per dollar, expiry (4) days and never, redemption (1,5) redemption rate versus earning | Tier overview and points activity log on page |
| members loyalty/LoyaltyMembers | none | Member definition and list limits on page. Search and customer links |
| rewards loyalty/LoyaltyRewards | create (2,4) category, points cost and stock | Available rewards, empty state and list on page |
| tiers loyalty/LoyaltyTiers | threshold (4) ordering and qualification, discount (1,4) discount percentage | Editing existing tiers on page |
| segments segments/Segments | quick (4,5) quick creation and all rules, delete (2,3) deletion | Search, counts and links on page |
| segment-builder segments/SegmentBuilder | rules (4,5) fields, operators, values and matching | Name, color and description need no separate help |
| segment segments/SegmentDetail | none | Membership, customer count, average spend, trend and refresh on page |
| campaigns campaigns/Campaigns | edit (2,3) existing campaign description and schedule in both editors, activate (2,5) draft status and audience, pause (2,5) status change, delete (3) confirmation | Filters, metrics, edit and loaded results on page |
| email campaigns/EmailCampaign | variables (4,5) composer tokens, template (3,5) replacement, audience (2,5) eligible recipients, send (2,3) saving versus sending via campaigns/SendCampaignModal | Subject, body, preview, name and description on page |
| sms campaigns/SMSCampaign | message (4,5) variables and counter in shared/components/crm, audience (5) preview versus selected segment, activate (2,3) status versus delivery | Draft, name, description and message on page |
| campaign campaigns/CampaignDetail | engagement (1,5) sent, delivered, opens and clicks, revenue (1,5) attribution | Chart, unsubscribe counts and empty data. Send reuses confirmation |
| templates templates/Templates | create (4,5) channel, category, subject and body | Duplicate versus Use and template availability on page |
| feedback feedback/Feedback | score (1,4) NPS, promoters and detractors | Recent reviews and average rating on page |
| settings settings/Settings | timezone (2,4) business setting, sender (2,5) from address, name and SMS sender, consent (2,5) default opt in | Business details link to Portal |
| leads sales/Leads, components/LeadFilters and LeadFormModal | filters (4,5) dates, attempts and contact source, create (4,5) source, assignee and value billing, bulk (2,5) assignment and status, delete (3) bulk confirmation | Selection scope, search, totals and call session entry on page |
| lead sales/LeadDetail and components/LeadModals | assign (2,5) immediate rep changes on lead and deal, convert (2,3) deal creation, nurture (1,5) qualification versus nurture, disqualify (2,5) reason and reopening, delete (3) confirmation | Contact, estimates, attempts, rep and conversion link. Reuse lead form and activity controls |
| lead-import sales/LeadImport | mapping (4) file and required columns, duplicates (2,5) skip versus fill, defaults (2,4) assignment, source and billing, submit (2,3) preview and result, stop (2,3,5) already sent rows, undo (3,5) recent import reversal | File choice, progress, failure download and row status on page |
| calls sales/CallSession and components/CallOutcomePrompt, CallOutcomeModal | outcome (2,5) existing call task outcome prompt versus saved activity, skip (2,5) skipping versus logging | Queue, previous, attempts and exit on page. Shared prompt also appears in Work |
| deals sales/Deals and components/DealModals | metrics (1,4) pipeline, weighted and won values, move (2) board and detail stage changes, create (4,5) pipeline, owner and stage, value (4,5) products, quantities and billing period | Search, board versus list, filters, paging and edit on page |
| deal sales/DealDetail and components/DealModals | win (2,3) contract and signature defaults, lose (2,3) reason, reopen (2,5) stage and contract, delete (3) confirmation | Customer links, probability, first year, lead and contract on page. Reuse deal form |
| tasks sales/Tasks and components/Activity | log (2,4) type, duration, outcome and notes, finish (2,5) completing an existing call, follow-up (2,5) attaching a task, activity-delete (3) timeline deletion, create (2,4) task type and due date, actions (2,3,5) completion, reopening and deletion | Shared lead and deal dialogs and dashboard follow ups. Today, overdue and upcoming, filters, editing and counts on page |
| pipelines sales/Pipelines | stages (2,4) order, probability and removal, delete (3) confirmation | Default badge on page. No marker on names |
| contracts sales/Contracts and components/ContractModal | deal (2,5) optional association, billing (4,5) amount, seats and billing, dates (2,4) start, end and signature | Plan, status filter, draft, editing and notes on page |

The two CRM automation routes redirect to Hub automations. Hub covers both pages. The settings redirect uses the single Portal settings page. CRM sales pages share the CRM shell and are included here.
