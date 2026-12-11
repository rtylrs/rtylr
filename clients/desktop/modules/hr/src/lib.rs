//! HR (and the Recruit admin) for the desktop Portal. Routes, guards and the
//! sidebar mirror `clients/app/src/modules/hr/{routes,settingsRoutes,navigation}`
//! and `modules/recruit/{routes,navigation}`.

pub mod api;
pub mod config;
pub mod json;
pub mod logic;
pub mod pages;
pub mod ui;

use pages::{leave, lifecycle, overview, payroll, people, performance, recruit, shifts, time};
use rtylr_core::access::{self, EffectiveAccess};
use rtylr_ui::prelude::*;

const VIEW: Guard = Guard::Perm("hr:employees:view");
const MANAGE: Guard = Guard::Perm("hr:employees:manage");
const SCHEDULES: Guard = Guard::Perm("hr:schedules:manage");
const REQUEST: Guard = Guard::Perm("hr:time_off:request");
const APPROVE: Guard = Guard::Perm("hr:time_off:approve");
const PAYROLL: Guard = Guard::Perm("hr:payroll:view");
const HR: Guard = Guard::App("hr");

fn recruit_careers(a: Option<&EffectiveAccess>) -> bool {
    access::can_any(a, &["recruit:jobs:view", "recruit:jobs:manage"])
}

/// The web's `getRecruitHomePath`: the first Recruit screen this user may open.
pub fn recruit_home(a: Option<&EffectiveAccess>) -> Option<&'static str> {
    if !access::has_app(a, "recruit") {
        return None;
    }
    if access::is_privileged(a) || recruit_careers(a) {
        return Some("/recruit/careers");
    }
    [
        ("recruit:candidates:view", "/recruit/submissions"),
        ("recruit:jobs:manage", "/recruit/sections"),
    ]
    .into_iter()
    .find(|(p, _)| access::can(a, p))
    .map(|(_, path)| path)
}

fn sidebar() -> Vec<NavSection> {
    vec![
        NavSection {
            title: Some("hrLayout.sections.workspace"),
            items: vec![
                NavItem::new("hrNav.dashboard", "/hr", IconName::LayoutDashboard, HR),
                NavItem::new("hrNav.staff", "/hr/staff", IconName::Users, VIEW),
                NavItem::new(
                    "hrNav.departments",
                    "/hr/departments",
                    IconName::Building2,
                    VIEW,
                ),
                // The web leaves the org chart item unguarded but its route
                // needs hr:employees:view; the route guard wins here too.
                NavItem::new("hrNav.orgChart", "/hr/org-chart", IconName::Network, VIEW),
                NavItem::new(
                    "hrNav.reportingLines",
                    "/hr/staff/reporting-lines",
                    IconName::GitBranch,
                    MANAGE,
                ),
            ],
        },
        NavSection {
            title: Some("hrLayout.sections.time"),
            items: vec![
                NavItem::new(
                    "hrNav.mySchedule",
                    "/hr/my-schedule",
                    IconName::CalendarDays,
                    HR,
                ),
                NavItem::new("hrNav.shifts", "/hr/shifts", IconName::Clock, SCHEDULES),
                NavItem::new(
                    "hrNav.schedule",
                    "/hr/schedule",
                    IconName::CalendarDays,
                    SCHEDULES,
                ),
                NavItem::new(
                    "hrNav.rosterBuilder",
                    "/hr/shifts/roster",
                    IconName::CalendarRange,
                    SCHEDULES,
                ),
                NavItem::new(
                    "hrNav.timeLogging",
                    "/hr/time",
                    IconName::CirclePlay,
                    Guard::Custom(config::nav_time_logging),
                ),
                NavItem::new(
                    "hrNav.timesheets",
                    "/hr/timesheets",
                    IconName::Timer,
                    SCHEDULES,
                ),
                NavItem::new(
                    "hrNav.attendance",
                    "/hr/attendance",
                    IconName::CalendarCheck,
                    Guard::Custom(config::nav_attendance),
                ),
                NavItem::new(
                    "hrNav.approvals",
                    "/hr/timesheets/approvals",
                    IconName::SquareCheck,
                    APPROVE,
                ),
                NavItem::new("hrNav.leave", "/hr/leave", IconName::TreePalm, REQUEST),
                NavItem::new(
                    "hrNav.overtime",
                    "/hr/overtime",
                    IconName::ClockArrowUp,
                    REQUEST,
                ),
                NavItem::new(
                    "hrNav.calendar",
                    "/hr/calendar",
                    IconName::Calendar,
                    REQUEST,
                ),
            ],
        },
        NavSection {
            title: Some("hrLayout.sections.people"),
            items: vec![
                NavItem::new(
                    "hrNav.reviews",
                    "/hr/reviews",
                    IconName::ClipboardList,
                    VIEW,
                ),
                NavItem::new(
                    "hrNav.oneOnOnes",
                    "/hr/one-on-ones",
                    IconName::MessageSquare,
                    HR,
                ),
                NavItem::new(
                    "hrNav.performance",
                    "/hr/performance",
                    IconName::ChartColumn,
                    VIEW,
                ),
                NavItem::new(
                    "hrNav.myReview",
                    "/hr/performance/my-review",
                    IconName::Star,
                    HR,
                ),
                NavItem::new("hrNav.goals", "/hr/performance/goals", IconName::Target, HR),
                NavItem::new(
                    "hrNav.onboarding",
                    "/hr/onboarding",
                    IconName::Rocket,
                    MANAGE,
                ),
                NavItem::new(
                    "hrNav.offboarding",
                    "/hr/offboarding",
                    IconName::LogOut,
                    MANAGE,
                ),
                NavItem::new(
                    "hrNav.training",
                    "/hr/training",
                    IconName::GraduationCap,
                    MANAGE,
                ),
            ],
        },
        NavSection {
            title: Some("hrLayout.sections.hr"),
            items: vec![
                NavItem::new(
                    "hrNav.payroll",
                    "/hr/payroll",
                    IconName::DollarSign,
                    Guard::Custom(config::nav_payroll),
                ),
                NavItem::new(
                    "hrNav.myPaySlips",
                    "/hr/payroll/my-payslips",
                    IconName::Receipt,
                    HR,
                ),
                NavItem::new(
                    "hrNav.payrollConfig",
                    "/settings/hr/payroll-config",
                    IconName::Settings,
                    Guard::Perm("hr:payroll:manage"),
                ),
                NavItem::new("hrNav.benefits", "/hr/benefits", IconName::Shield, HR),
                NavItem::new(
                    "hrNav.equipment",
                    "/hr/equipment",
                    IconName::Package,
                    Guard::Custom(config::nav_equipment),
                ),
                NavItem::new(
                    "hrNav.assets",
                    "/hr/equipment/assets",
                    IconName::HardDrive,
                    Guard::Custom(config::nav_equipment),
                ),
                NavItem::new("hrNav.documents", "/hr/documents", IconName::FileText, HR),
                NavItem::new(
                    "hrNav.reports",
                    "/hr/reports",
                    IconName::FileChartColumn,
                    VIEW,
                ),
                NavItem::new(
                    "hrNav.operations",
                    "/hr/operations",
                    IconName::Timer,
                    SCHEDULES,
                ),
                NavItem::new("hrNav.settings", "/settings/hr", IconName::Settings, MANAGE),
            ],
        },
        NavSection {
            title: Some("appNames.short.recruit"),
            items: vec![
                NavItem::new(
                    "recruitAdmin.nav.careers",
                    "/recruit/careers",
                    IconName::Briefcase,
                    Guard::Custom(recruit_careers),
                ),
                NavItem::new(
                    "recruitAdmin.nav.submissions",
                    "/recruit/submissions",
                    IconName::Inbox,
                    Guard::Perm("recruit:candidates:view"),
                ),
                NavItem::new(
                    "recruitAdmin.nav.sections",
                    "/recruit/sections",
                    IconName::LayoutGrid,
                    Guard::Perm("recruit:jobs:manage"),
                ),
                NavItem::new(
                    "recruitAdmin.nav.branding",
                    "/settings/recruit",
                    IconName::Palette,
                    Guard::Perm("recruit:jobs:manage"),
                ),
            ],
        },
    ]
}

/// `/hr/schedule` and `/hr/shifts/roster` fall back to the caller's own
/// schedule for anyone without `hr:schedules:manage`, as on the web.
fn schedule_or_self(m: &RouteMatch, window: &mut Window, cx: &mut App) -> AnyView {
    if can(cx, "hr:schedules:manage") {
        shifts::schedule(m, window, cx)
    } else {
        shifts::my_schedule(m, window, cx)
    }
}

fn roster_or_self(m: &RouteMatch, window: &mut Window, cx: &mut App) -> AnyView {
    if can(cx, "hr:schedules:manage") {
        shifts::roster(m, window, cx)
    } else {
        shifts::my_schedule(m, window, cx)
    }
}

fn routes() -> Vec<RouteSpec> {
    vec![
        RouteSpec::new("/hr/setup", MANAGE, overview::setup),
        RouteSpec::new("/hr", HR, overview::dashboard),
        RouteSpec::new("/hr/employees", VIEW, people::employees),
        RouteSpec::new("/hr/employees/new", MANAGE, people::new_employee),
        RouteSpec::new("/hr/employees/:id", VIEW, people::employee_detail),
        RouteSpec::new("/hr/staff", VIEW, people::staff),
        RouteSpec::new("/hr/staff/reporting-lines", MANAGE, people::reporting_lines),
        RouteSpec::new("/hr/staff/:id", VIEW, people::staff_profile),
        RouteSpec::new("/hr/departments", VIEW, people::departments),
        RouteSpec::new("/hr/org-chart", VIEW, people::org_chart),
        RouteSpec::new("/hr/shifts", SCHEDULES, shifts::shifts),
        RouteSpec::new("/hr/shifts/roster", HR, roster_or_self),
        RouteSpec::new("/hr/my-schedule", HR, shifts::my_schedule),
        RouteSpec::new("/hr/schedule", HR, schedule_or_self),
        RouteSpec::new("/hr/time", HR, time::time_logging),
        RouteSpec::new("/hr/timesheets", SCHEDULES, time::timesheets),
        RouteSpec::new(
            "/hr/timesheets/approvals",
            APPROVE,
            time::timesheet_approvals,
        ),
        RouteSpec::new("/hr/timesheets/:id", SCHEDULES, time::timesheet_detail),
        RouteSpec::new("/hr/attendance", HR, time::attendance),
        RouteSpec::new("/hr/operations", SCHEDULES, time::operations),
        RouteSpec::new("/hr/time-off", REQUEST, leave::time_off),
        RouteSpec::new("/hr/time-off/new", REQUEST, leave::time_off_new),
        RouteSpec::new("/hr/calendar", REQUEST, leave::calendar),
        RouteSpec::new("/hr/leave", REQUEST, leave::leave),
        RouteSpec::new("/hr/leave/new", REQUEST, leave::leave_new),
        RouteSpec::new("/hr/overtime", REQUEST, leave::overtime),
        RouteSpec::new("/hr/payroll", PAYROLL, payroll::payroll),
        RouteSpec::new("/hr/payroll/my-payslips", HR, payroll::my_payslips),
        RouteSpec::new("/hr/payroll/my-payslips/view", HR, payroll::payslip),
        RouteSpec::new("/hr/payroll/payslips", HR, |_, _, cx| {
            ui::redirect("/hr/payroll/my-payslips", cx)
        }),
        RouteSpec::new("/hr/payslips", HR, |_, _, cx| {
            ui::redirect("/hr/payroll/my-payslips", cx)
        }),
        RouteSpec::new("/hr/payroll/:id", PAYROLL, payroll::payroll_run),
        RouteSpec::new("/hr/reviews", VIEW, performance::reviews),
        RouteSpec::new("/hr/reviews/new", VIEW, performance::review_new),
        RouteSpec::new("/hr/one-on-ones", HR, performance::one_on_ones),
        RouteSpec::new("/hr/performance", VIEW, performance::performance),
        RouteSpec::new(
            "/hr/performance/cycles/:id",
            VIEW,
            performance::cycle_detail,
        ),
        RouteSpec::new("/hr/performance/my-review", HR, performance::my_review),
        RouteSpec::new("/hr/performance/goals", HR, performance::goals),
        RouteSpec::new("/hr/onboarding", MANAGE, lifecycle::onboarding),
        RouteSpec::new(
            "/hr/onboarding/templates",
            MANAGE,
            lifecycle::onboarding_templates,
        ),
        RouteSpec::new("/hr/offboarding", MANAGE, lifecycle::offboarding),
        RouteSpec::new("/hr/documents", HR, lifecycle::documents),
        RouteSpec::new("/hr/equipment", HR, lifecycle::equipment),
        RouteSpec::new("/hr/equipment/assets", HR, lifecycle::assets),
        RouteSpec::new("/hr/benefits", HR, lifecycle::benefits),
        RouteSpec::new("/hr/training", MANAGE, lifecycle::training),
        RouteSpec::new("/hr/reports", VIEW, overview::reports),
        RouteSpec::new("/hr/settings", HR, |_, _, cx| {
            ui::redirect("/settings/hr", cx)
        }),
        RouteSpec::new("/hr/settings/payroll-config", HR, |_, _, cx| {
            ui::redirect("/settings/hr/payroll-config", cx)
        }),
        RouteSpec::new("/hr/settings/roles-permissions", HR, |_, _, cx| {
            ui::redirect("/roles", cx)
        }),
        RouteSpec::new("/hr/settings/leave-policy", HR, |_, _, cx| {
            ui::redirect("/settings/hr/leave-policy", cx)
        }),
        RouteSpec::new("/settings/hr", MANAGE, overview::settings),
        RouteSpec::new(
            "/settings/hr/payroll-config",
            Guard::Perm("hr:payroll:manage"),
            payroll::payroll_settings,
        ),
        RouteSpec::new("/settings/hr/leave-policy", APPROVE, leave::leave_settings),
        // Unknown HR paths go home, like the web's catch-all.
        RouteSpec::new("/hr/*", HR, |_, _, cx| ui::redirect("/hr", cx)),
        RouteSpec::new("/recruit", Guard::App("recruit"), |_, _, cx| {
            let home = recruit_home(effective_access(cx)).unwrap_or("/");
            ui::redirect(home, cx)
        }),
        RouteSpec::new(
            "/recruit/careers",
            Guard::Custom(recruit_careers),
            recruit::careers,
        ),
        RouteSpec::new(
            "/recruit/submissions",
            Guard::Perm("recruit:candidates:view"),
            recruit::submissions,
        ),
        RouteSpec::new(
            "/recruit/sections",
            Guard::Perm("recruit:jobs:manage"),
            recruit::sections,
        ),
        RouteSpec::new(
            "/recruit/customization",
            Guard::App("recruit"),
            |_, _, cx| ui::redirect("/settings/recruit", cx),
        ),
        RouteSpec::new(
            "/settings/recruit",
            Guard::Perm("recruit:jobs:manage"),
            recruit::branding,
        ),
    ]
}

pub fn module() -> ModuleSpec {
    ModuleSpec {
        id: "hr",
        prefixes: &["/hr", "/settings/hr", "/recruit", "/settings/recruit"],
        rail: Some(RailEntry {
            label: "appNames.short.hr",
            icon: IconName::IdCard,
            order: 60,
            bottom: false,
            guard: HR,
            // The web rail links to `/hr` whenever the HR app is reachable.
            home: |a| access::has_app(a, "hr").then(|| "/hr".into()),
        }),
        sidebar: sidebar(),
        routes: routes(),
        immersive: false,
    }
}

#[cfg(test)]
mod tests {
    use super::recruit_home;
    use rtylr_api::contracts::hub::user::v1::EffectiveAppAccess;
    use rtylr_core::access::EffectiveAccess;

    fn member(perms: &[&str]) -> EffectiveAccess {
        EffectiveAccess {
            apps: vec![EffectiveAppAccess {
                app_id: "recruit".into(),
                licensed: true,
                has_access: true,
                permissions: perms.iter().map(|p| p.to_string()).collect(),
                ..Default::default()
            }],
            ..Default::default()
        }
    }

    #[test]
    fn recruit_home_is_the_first_allowed_screen() {
        assert_eq!(
            recruit_home(Some(&member(&["recruit:jobs:view"]))),
            Some("/recruit/careers")
        );
        assert_eq!(
            recruit_home(Some(&member(&["recruit:candidates:view"]))),
            Some("/recruit/submissions")
        );
        assert_eq!(recruit_home(Some(&member(&[]))), None);
        assert_eq!(recruit_home(None), None);
    }

    #[test]
    fn every_route_pattern_is_unique() {
        let routes = super::routes();
        let mut seen = std::collections::HashSet::new();
        for r in &routes {
            assert!(seen.insert(r.pattern), "duplicate route {}", r.pattern);
        }
    }
}
