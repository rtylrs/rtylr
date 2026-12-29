# HR guide inventory

Checked against main at 13414ccd483a75b1f1aa94708aae78537098097f. Sources below are in clients/app/src/modules/hr/features, with .tsx omitted. routes.tsx and settingsRoutes.tsx define access, redirects and aliases. The first column is the page topic under hr. Additional topic names follow it after a dot. Numbers refer to the five selection rules in plan 4.

Omit ordinary names, addresses, contact details, descriptions, notes, unremarkable dates, search, filters, sorting, paging, next, back, cancel, retry, refresh, ordinary saves, row actions, icon tools and navigation throughout. Reuse page guidance for empty and error states. Keep compensation, approval, management and export guidance under the corresponding access checks.

| Page and source | Additional topics | Other omissions |
| --- | --- | --- |
| setup setup-wizard/SetupWizard and steps | company (2) shared profile, schedule (4) days and overtime, locations (2,4) single location needs both name and address, payroll (4) period and payday, departments (2,3) independent creation, employees (2,5) adding versus importing | Information-only notifications, progress and preview roles, unavailable CSV |
| dashboard dashboard/Dashboard and widgets | payroll (4) zero placeholder, approvals (5) queue scope | Reordering, quick actions, headcount, attendance, hours and shifts summarized on page |
| employees employees/Employees | none | Directory versus account covered by page, filters and status |
| employee employees/EmployeeDetail and documents/DocumentVault | compensation (4) salary, upload (2,4) file storage and expiry | Employment summary, tabs, document list |
| new-employee employees/NewEmployee, CreateLocationForm and departments/CreateDepartmentForm | member (2,5) linked account, mode (2,5) access, pay (4) monthly and hourly amounts, department (2) shared creation, location (2) shared creation | Contract type and start date. Explain omitted job title and status on page |
| staff staff/Staff | none | Invitation destination and department filter |
| profile staff/EmployeeProfile | balances (4,5) matched employee | Contact, bio, employment, emergency details, documents, training and benefits summaries |
| edit-staff staff/StaffEdit | manager (2) reporting line, compensation (4) rates, end (2,5) end date | Basic and emergency details, role and department |
| reporting staff/ReportingLines | manager (2) impact on Work | Team selection |
| departments departments/Departments and CreateDepartmentForm | salary (4) average | Head, size and workforce share |
| org-chart departments/OrgChart | none | Invite link and chart navigation |
| shifts shifts/Shifts | none | Counts, week and day selection |
| my-schedule shifts/MySchedule | none | Also used on schedule and roster for self view |
| schedule shifts/Schedule | publish (2) weekly scope, shift (4) times, delete (3) removal at list header | Color, week and employee picker |
| roster shifts/RosterBuilder | assign (2,4) shift template, publish (2,4) conflicts, outcome (2) recording actual status | Employee picker and weekly paging |
| attendance attendance/Attendance and ClockInWidget | clock (2,5) app and location selection, breaks (2,5) start and end | QR, PIN and GPS unavailable in the returned configuration, history and duration on page |
| time time-logging/TimeLogging, ActiveTimer and TimeEntryForm | timer (2) stop, duration (4,5) start and end or minutes, billable (2) costing, delete (3) removal at list header | Description and row details |
| timesheets timesheets/TimesheetsList | none | Counts and status filters |
| timesheet timesheets/TimesheetDetail | submit (2) draft review and rejection | Entries and totals |
| approvals timesheets/approvals/TimesheetApprovals | approve (2) approved time, reject (2,4) reason | Employee, date and entry count |
| leave leave/Leave, LeaveBalances, TeamLeave and LeaveCalendar | balance (4) pending days, approve (2) team decision and rejection reason, calendar (5) team visibility | /time-off uses the same page. Employee and year filters |
| request leave/LeaveRequestForm | policy (4) allowance and notice, dates (4) overlap and past dates | /time-off/new shares the form. Notes and setup link. Cover no profile and no policies on page |
| calendar calendar/Calendar | none | Month controls, employee and leave type |
| overtime overtime/Overtime and OvertimeRequestForm | planned (4) minutes, decision (2) approval | Reason and status filters |
| operations operations/Operations | labor (4) blended rate, gps (2,5) location check only on compensation tab, swap (2,5) incomplete submission, breaks (2) lunch, alerts (4) missing overtime data | Availability grid, dates and reasons. No swap decision because the list endpoint only returns shifts |
| payroll payroll/Payroll and shared/components/PayrollConfigGuard | trigger (2,4) current month and duplicate runs, totals (4) all loaded runs | Status and employee counts |
| run payroll/PayrollRunDetail | approve (2,3) finality, journal (2,3) Finance effect, export (4) CSV, deductions (4) deductions above gross | Employee rows and hours |
| payslips payroll/MyPaySlips | none | /payslips and /payroll/payslips redirect here |
| payslip payroll/PaySlip | net (4) earnings less deductions | Period, employee and back link |
| reports reports/Reports and ReportTable | generate (4) period and filters, export (4,5) PDF and CSV | Type options, row count and no results |
| reviews reviews/Reviews | none | Rating display and new link |
| new-review reviews/ReviewForm | participants (5) employee versus reviewer, rating (4) overall score | Goals, values, skills and notes |
| meetings reviews/OneOnOnes | schedule (2,4) manager, report, duration and comma-separated topics | List |
| performance performance/Performance and CreateCycleForm | period (4) date range, open (2) cycle transition | Name and status filters |
| cycle performance/ReviewCycleDetail | share (2,3) visibility | Review type, reviewer, goal weights and rating |
| my-review performance/MyReview | none | Form unreachable because the list omits the cycle and the server requires an exact match |
| goals performance/GoalsList | weight (4) scale | Title and description |
| onboarding onboarding/OnboardingManagement | progress (4) overdue and completion counts | Range, employee, overdue and templates link |
| templates onboarding/ChecklistTemplates | trigger (2,5) onboarding versus offboarding | Name and count |
| offboarding onboarding/Offboarding | none | Checklist tasks and toggles unreachable through missing training route |
| documents documents/Documents | upload (2,4) selected employee and file, delete (3) removal at list header | Type and expiry filter |
| benefits benefits/Benefits | none | Explain immediate enrollment, costs and status on page, omit repeated plan buttons |
| training training/Training | none | Required badge and progress |
| settings settings/Settings and CompanyDirectorySetting | hours (4) week start and unsaved hours, directory (2) visibility, pto (5) unsaved allowance versus policies, currency (2) defaults | Industry, policy links |
| payroll-config settings/payroll-config/PayrollConfigSettings | payday (4) pay periods and day, overtime (2) configuration | Save and status notice |
| leave-policy settings/LeavePolicySettings and LeavePolicyEditForm | accrual (1,4) annual versus monthly, carryover (1,4) limits and notice, approval (2) paid and approval choices, edit (2) existing policy | Name and creation date |

HR config redirects to setup as needed. Legacy settings URLs redirect to the matching settings pages or Hub roles. No extra markers for those redirects or the unused roles editor.

Defer Equipment, AssetRegister and EquipmentRequestForm. Both routes depend on equipmentEnabled, absent from the setup API in services/onion/contexts/hr-setup/src/api.rs. That response also omits clockInMethods, so attendance uses its app fallback. Onboarding.tsx is not mounted by OnboardingManagement.
