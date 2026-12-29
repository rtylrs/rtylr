# Finance guide inventory

English facts checked against `origin/main` at `7a3da407d784d8987e6f4d81210250c55f749bbe`. Paths start at clients/app/src/modules/finance/features and end in .tsx. Shared components below are in ../shared/components. Routes and access come from ../routes.tsx, ../navigation.ts and FinanceSettingsGate. Each row gets the page marker finance.<page>. Other IDs append the listed suffix. Numbers refer to terminology (1), an effect elsewhere (2), a difficult reversal (3), an unstated rule (4) or easily confused choices (5).

Omit ordinary names, notes, descriptions, dates without special rules, navigation, search, filters, sorting, row actions, icon tools, paging, refresh, retry, close, cancel and generic save throughout. Loading and error states need no separate topic. Empty states use the page or form guidance, including first record, no matching filters, no bank accounts and no transactions. Match permissions on actions, including read-only settings and reconciliation. Shared dialogs get one marker each, regardless of entry point.

| Page and source | Additional markers | Other omissions |
| --- | --- | --- |
| dashboard dashboard/Dashboard | outstanding (1,5) overdue subset | Revenue, expense and profit cards covered together, chart, activity and alert links repeat destinations |
| invoices invoices/Invoices | exports (4,5) QuickBooks and Xero, bulk (2,4) selection and send sequence, hours (2,4) unbilled time, recipient and draft | Status and due date in page, new and recurring links, disabled PDF. Send and payment dialogs below |
| new-invoice invoices/NewInvoice, ClientSelect, LineItemRow, InvoicePreview, TaxBreakdown | client (2,5) CRM link and clones, project (2) Work attribution, contract (2,4) prefill, tax (1,4) line requirements and tax at items section, discount (4) unit and calculation, send (2,5) draft versus sent | Issue and due dates covered in page, step links, item description, quantity, price, add and remove, preview and totals |
| invoice invoices/InvoiceDetail, SendInvoiceModal, RecordPaymentModal, ConfirmDialog | project (2) reassignment, clone (2,5), void (3), send (2,5) send or resend, payment (2,4) amount, method, date and reference | Print and disabled PDF, client, totals, due and history explained by page. Reuse dialogs on list |
| recurring recurring-invoices/RecurringInvoices | schedule (2,4) template, frequency and next date, pause (2,5) status column | Template paging, refresh, new opens form |
| quotes quotes/Quotes | status (2,5) accepting versus conversion at status header | Client, amount, expiry, description, view details, date, count and total |
| expenses expenses/Expenses | totals (4,5) month, filters and currency, export (4) month and filter scope, approval (2,5) ordinary versus register review at status header for approvers | Month picker, category chart, status, supplier, register filter, receipt count and source explained in page |
| new-expense expenses/NewExpense, ReceiptUpload | supplier (2,5) link versus vendor, receipt (2,4) uploading before submission, submit (2) approval | Amount, date, category, method and notes. No separate marker on file picker |
| expense expenses/ExpenseDetail, CorrectExpenseModal, ReviewDecisionModal, RegisterRateField, ConfirmDialog, ReceiptUpload | receipt (2) immediate change, delete (3), approval (2,5) approve or reject, confirm (2,5) register review, correct (2,4) allowed fields and reason, rate (4) direction, reject (2,5) review reason, settle (2,5) account or cash, write-off (2,3) | Register card covers cashier, location, method, receipt number and review history. Action sets are mutually exclusive. No marker on view receipt |
| categories categories/Categories, ConfirmDialog | delete (2,3) existing associations | Create, edit, name and color covered by page |
| bills bills/Bills | supplier (2,5) supplier versus vendor, erp (1,2) origin, payment (2,4) selected bills, method and date | Amount, description, due date, totals, status, selection and disabled scheduling |
| bank bank-feeds/BankFeeds | total (4,5) currencies and displayed sum, connect (1,5) manual tracking, balance (4) opening balance and currency | Account name, bank, type, optional last four, account selection and transaction list |
| reconcile reconcile/Reconcile, reconcile/reconcileHelper.ts | auto (2,4) exact matches and partial success | Candidates and manual matching in page. View-only notice, bank link, unmatched count and empty states in page |
| profit-loss profit-loss/ProfitLoss | costs (1,4) direct costs versus operating expenses, margin (1,5) gross and net, export (4) period and contents | Period picker, revenue, paid invoices and pending expenses in page |
| balance-sheet balance-sheet/BalanceSheet | assets (1) bank, receivables and inventory, equity (1,5) liabilities and income, balance (4) equality | As-of date and empty sections in page |
| cash-flow cash-flow/CashFlow, CashFlowChart, PeriodSelector | net (1,5) inflow and outflow versus profit | Period and chart in page |
| tax-report tax/TaxReport | owed (1,5) collected versus owed, export (4) paid figure and period | Period tabs, manage rates link |
| journal journal/Journal | entry (2,4) account, memo and date, lines (1,4) debits, credits and balancing | Remove line, amount and totals covered together |
| accounts chart-of-accounts/ChartOfAccounts, AccountTypeBadge | type (1,4) account class and optional code | Name, type tabs, balance covered by page |
| tax tax/Tax | rate (4) percentage format, default (2,5) new versus existing default | Name and default badge |
| settings settings/Settings | identity (2) shared name, billing email and color, prefix (2,4) | Anchor to introduction. Read-only defaults, currency and notes in page, color picker, tax link, global search and keyboard shortcuts |

The Finance shell, GlobalSearch, TrialBanner, OverdueInvoicesWidget, status badges and shared formatters are not separate routes. No marker on disabled controls or navigation. Check register review separately from the disabled POS register screen.
