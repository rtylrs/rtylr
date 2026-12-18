//! Flow's routes, sidebar and route guards, mirroring the web's
//! `routes.tsx`, default sidebar (`sidebarPreferences.ts`) and the Flow branch
//! of `canAccessPortalPath`.

use crate::pages;
use rtylr_core::access::{self, EffectiveAccess};
use rtylr_ui::prelude::*;

/// What a Flow path needs, per `canAccessPortalPath`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Need {
    /// Flow access alone: inbox, time, leave, directory, presence, settings.
    App,
    Projects,
    Tasks,
}

const PROJECT_PREFIXES: &[&str] = &[
    "/flow/projects",
    "/flow/p/",
    "/flow/cycles",
    "/flow/milestones",
    "/flow/roadmap",
    "/flow/team",
    "/flow/views",
    "/flow/insights",
];

pub fn need_for(path: &str) -> Need {
    let p = path.split('?').next().unwrap_or(path);
    if p == "/flow"
        || p == "/flow/start"
        || p.starts_with("/flow/settings")
        || p == "/settings/flow"
        || p == "/flow/leave"
        || p.starts_with("/flow/time")
        || p == "/flow/directory"
        || p == "/flow/presence"
        || p == "/flow/inbox"
    {
        return Need::App;
    }
    let project = PROJECT_PREFIXES.iter().any(|prefix| {
        if prefix.ends_with('/') {
            p.starts_with(prefix)
        } else {
            p == *prefix || p.starts_with(&format!("{prefix}/"))
        }
    });
    if project {
        Need::Projects
    } else {
        Need::Tasks
    }
}

pub fn can_open(path: &str, a: Option<&EffectiveAccess>) -> bool {
    access::has_app(a, "flow")
        && match need_for(path) {
            Need::App => true,
            Need::Projects => access::can(a, "flow:projects:view"),
            Need::Tasks => access::can(a, "flow:tasks:view"),
        }
}

/// The web's `getFlowHomePath`.
pub fn home(a: Option<&EffectiveAccess>) -> Option<String> {
    let path = if can_open("/flow/my-issues", a) {
        "/flow/my-issues"
    } else if can_open("/flow/projects", a) {
        "/flow/projects"
    } else {
        "/flow/start"
    };
    Some(path.into())
}

fn app_guard(a: Option<&EffectiveAccess>) -> bool {
    access::has_app(a, "flow")
}
fn projects_guard(a: Option<&EffectiveAccess>) -> bool {
    app_guard(a) && access::can(a, "flow:projects:view")
}
fn tasks_guard(a: Option<&EffectiveAccess>) -> bool {
    app_guard(a) && access::can(a, "flow:tasks:view")
}

pub const APP: Guard = Guard::Custom(app_guard);
pub const PROJECTS: Guard = Guard::Custom(projects_guard);
pub const TASKS: Guard = Guard::Custom(tasks_guard);

pub fn guard(path: &str) -> Guard {
    match need_for(path) {
        Need::App => APP,
        Need::Projects => PROJECTS,
        Need::Tasks => TASKS,
    }
}

fn item(label: &'static str, path: &'static str, icon: IconName) -> NavItem {
    NavItem::new(label, path, icon, guard(path))
}

/// The default sidebar: pinned items, then Plan, Team and Time, then
/// settings. Saved sidebar customizations and the per-project list are not
/// carried over; projects are reached through All projects.
pub fn sidebar() -> Vec<NavSection> {
    vec![
        NavSection {
            title: None,
            items: vec![
                item("flowNav.inbox", "/flow/inbox", IconName::Inbox),
                item("flow.shell.myTasks", "/flow/my-issues", IconName::ListTodo),
                item(
                    "flow.shell.teamTasks",
                    "/flow/team-tasks",
                    IconName::UsersRound,
                ),
                item("flowNav.focusToday", "/flow/today", IconName::Sun),
                item(
                    "flow.allProjects.title",
                    "/flow/projects",
                    IconName::LayoutGrid,
                ),
                item("flow.shell.triage", "/flow/triage", IconName::Eye),
            ],
        },
        NavSection {
            title: Some("flow.shell.plan"),
            items: vec![
                item("flow.shell.roadmap", "/flow/roadmap", IconName::Map),
                item("flow.shell.cycles", "/flow/cycles", IconName::Timer),
                item(
                    "flow.shell.milestones",
                    "/flow/milestones",
                    IconName::Milestone,
                ),
                item("flow.shell.timeline", "/flow/timeline", IconName::Timer),
                item("flow.shell.calendar", "/flow/calendar", IconName::Calendar),
                item("flow.shell.views", "/flow/views", IconName::Eye),
                item("flow.shell.archive", "/flow/archive", IconName::Archive),
            ],
        },
        NavSection {
            title: Some("flow.shell.team"),
            items: vec![
                item("flow.shell.workload", "/flow/team", IconName::Users),
                item(
                    "flow.shell.insights",
                    "/flow/insights",
                    IconName::ChartColumn,
                ),
            ],
        },
        NavSection {
            title: Some("flow.time.heading"),
            items: vec![
                item("flow.leave.heading", "/flow/leave", IconName::Calendar),
                item("flow.time.myDay", "/flow/time", IconName::Clock),
                item("flow.time.team", "/flow/time/team", IconName::Users),
                item(
                    "flow.time.reports",
                    "/flow/time/reports",
                    IconName::ChartColumn,
                ),
                item(
                    "flow.directory.heading",
                    "/flow/directory",
                    IconName::Contact,
                ),
                item("flow.presence.heading", "/flow/presence", IconName::Radar),
            ],
        },
        NavSection {
            title: None,
            items: vec![item(
                "flowNav.settings",
                "/settings/flow",
                IconName::Settings,
            )],
        },
    ]
}

macro_rules! page {
    ($ty:path) => {
        |m, window, cx| cx.new(|cx| <$ty>::new(m, window, cx)).into()
    };
}

pub fn routes() -> Vec<RouteSpec> {
    use pages::*;
    let r = |pattern: &'static str, build: rtylr_ui::module::BuildPage| {
        RouteSpec::new(pattern, guard(pattern), build)
    };
    vec![
        r("/flow", page!(start::Redirect)),
        r("/flow/start", page!(start::StartPage)),
        r("/flow/my-issues", |m, w, cx| {
            cx.new(|cx| lists::TaskListPage::new(lists::Kind::Mine, m, w, cx))
                .into()
        }),
        r("/flow/team-tasks", |m, w, cx| {
            cx.new(|cx| lists::TaskListPage::new(lists::Kind::Team, m, w, cx))
                .into()
        }),
        r("/flow/today", |m, w, cx| {
            cx.new(|cx| lists::TaskListPage::new(lists::Kind::Today, m, w, cx))
                .into()
        }),
        r("/flow/triage", |m, w, cx| {
            cx.new(|cx| lists::TaskListPage::new(lists::Kind::Triage, m, w, cx))
                .into()
        }),
        r("/flow/inbox", page!(inbox::InboxPage)),
        r("/flow/task/:id", page!(task_detail::TaskDetailPage)),
        r("/flow/projects", page!(projects::ProjectsPage)),
        r("/flow/p/:projectId", page!(project::ProjectPage)),
        r("/flow/p/:projectId/:view", page!(project::ProjectPage)),
        r("/flow/cycles", page!(cycles::CyclesPage)),
        r("/flow/cycles/:cycleId", page!(cycles::CycleDetailPage)),
        r("/flow/milestones", page!(milestones::MilestonesPage)),
        r("/flow/views", page!(views::ViewsPage)),
        r("/flow/archive", page!(archive::ArchivePage)),
        r("/flow/roadmap", page!(insights::RoadmapPage)),
        r("/flow/insights", page!(insights::InsightsPage)),
        r("/flow/team", page!(insights::TeamPage)),
        r("/flow/timeline", page!(timeline::TimelinePage)),
        r("/flow/calendar", page!(calendar::CalendarPage)),
        r("/flow/time", page!(time::MyDayPage)),
        r("/flow/time/team", page!(time::TeamTimePage)),
        r("/flow/time/reports", page!(time::ReportsPage)),
        r("/flow/leave", page!(people::LeavePage)),
        r("/flow/directory", page!(people::DirectoryPage)),
        r("/flow/presence", page!(people::PresencePage)),
        r("/flow/settings", page!(settings::SettingsRedirect)),
        r("/settings/flow", page!(settings::SettingsPage)),
        r("/flow/github/callback", page!(start::WebOnlyPage)),
    ]
}

#[cfg(test)]
mod tests {
    use super::{can_open, home, need_for, Need};
    use rtylr_api::contracts::hub::user::v1::EffectiveAppAccess;
    use rtylr_core::access::EffectiveAccess;

    fn member(perms: &[&str]) -> EffectiveAccess {
        EffectiveAccess {
            subscribed_apps: vec!["flow".into()],
            apps: vec![EffectiveAppAccess {
                app_id: "flow".into(),
                licensed: true,
                has_access: true,
                permissions: perms.iter().map(|p| p.to_string()).collect(),
                ..Default::default()
            }],
            ..Default::default()
        }
    }

    #[test]
    fn paths_need_what_the_web_requires() {
        assert_eq!(need_for("/flow/inbox"), Need::App);
        assert_eq!(need_for("/flow/time/reports"), Need::App);
        assert_eq!(need_for("/settings/flow?section=time"), Need::App);
        assert_eq!(need_for("/flow/p/12/board"), Need::Projects);
        assert_eq!(need_for("/flow/cycles/4"), Need::Projects);
        assert_eq!(need_for("/flow/teams"), Need::Tasks);
        assert_eq!(need_for("/flow/team"), Need::Projects);
        assert_eq!(need_for("/flow/task/9"), Need::Tasks);
    }

    #[test]
    fn home_follows_the_first_screen_the_member_can_open() {
        let tasks = member(&["flow:tasks:view"]);
        assert_eq!(home(Some(&tasks)).as_deref(), Some("/flow/my-issues"));
        let projects = member(&["flow:projects:view"]);
        assert_eq!(home(Some(&projects)).as_deref(), Some("/flow/projects"));
        assert_eq!(home(Some(&member(&[]))).as_deref(), Some("/flow/start"));
        assert!(can_open("/flow/inbox", Some(&member(&[]))));
        assert!(!can_open("/flow/inbox", None));
    }
}
