//! Portal-level admin and platform screens: settings center, team, groups,
//! permissions, audit, notifications, billing, automations, extensions and
//! Caret. Routes mirror `clients/app/src/router.tsx`.

mod access;
mod audit;
mod roles;
mod team;
mod ui;

use access::*;
use rtylr_ui::prelude::*;
use ui::Redirect;

/// Settings, account, team and workspace administration.
pub fn module() -> ModuleSpec {
    ModuleSpec {
        id: "workspace",
        prefixes: &[
            "/settings",
            "/security",
            "/api-keys",
            "/team",
            "/roles",
            "/audit",
            "/notifications",
            "/billing",
            "/extensions",
            "/integrations",
            "/store",
            "/help",
            "/theme",
        ],
        rail: Some(RailEntry {
            label: "common.nav.settings",
            icon: IconName::Settings,
            order: 0,
            bottom: true,
            guard: Guard::SignedIn,
            home: |_| Some("/settings".into()),
        }),
        routes: with_handoffs(settings_routes(), &settings_sidebar()),
        sidebar: settings_sidebar(),
        immersive: false,
    }
}

/// Automations and webhooks (rail order 100).
pub fn automations_module() -> ModuleSpec {
    ModuleSpec {
        id: "automations",
        prefixes: &["/automations", "/webhooks"],
        rail: Some(RailEntry {
            label: "common.nav.automations",
            icon: IconName::Workflow,
            order: 100,
            bottom: false,
            guard: Guard::Custom(can_automations_area),
            home: automations_home,
        }),
        routes: with_handoffs(automation_routes(), &automations_sidebar()),
        sidebar: automations_sidebar(),
        immersive: false,
    }
}

fn automations_sidebar() -> Vec<NavSection> {
    vec![NavSection {
        title: None,
        items: vec![
            NavItem::new(
                "common.nav.automationWorkflows",
                "/automations",
                IconName::Workflow,
                Guard::Custom(can_automations),
            ),
            NavItem::new(
                "common.nav.webhooks",
                "/automations/webhooks",
                IconName::Webhook,
                Guard::Custom(can_api_keys),
            ),
        ],
    }]
}

/// Caret, the AI workspace (bottom of the rail).
pub fn caret_module() -> ModuleSpec {
    ModuleSpec {
        id: "caret",
        prefixes: &["/caret", "/chat"],
        rail: Some(RailEntry {
            label: "common.caret.buddy.title",
            icon: IconName::BotMessageSquare,
            order: 0,
            bottom: true,
            guard: Guard::SignedIn,
            home: |_| Some("/caret".into()),
        }),
        sidebar: vec![],
        routes: with_handoffs(caret_routes(), &caret_sidebar()),
        immersive: false,
    }
}

/// Caret has no sidebar on the web; this only gives its hand-off a title.
fn caret_sidebar() -> Vec<NavSection> {
    vec![NavSection {
        title: None,
        items: vec![NavItem::new(
            "common.caret.buddy.title",
            "/caret",
            IconName::BotMessageSquare,
            Guard::SignedIn,
        )],
    }]
}

/// Gives every sidebar path that has no desktop screen yet a page that opens
/// it in the web Portal, with the nav item's own guard, instead of a dead end.
/// Module crates register first, so their routes (e.g. `/settings/erp`) win.
fn with_handoffs(mut routes: Vec<RouteSpec>, sidebar: &[NavSection]) -> Vec<RouteSpec> {
    for item in sidebar.iter().flat_map(|s| &s.items) {
        let bare = item.path.split('?').next().unwrap_or(item.path);
        if !routes.iter().any(|r| r.pattern == bare) {
            routes.push(RouteSpec::new(bare, item.guard, web_handoff));
        }
    }
    routes
}

fn web_handoff(m: &RouteMatch, _: &mut Window, cx: &mut App) -> AnyView {
    let path = m.path.split('?').next().unwrap_or(&m.path).to_string();
    let title = [settings_sidebar(), automations_sidebar(), caret_sidebar()]
        .iter()
        .flatten()
        .flat_map(|s| &s.items)
        .find(|i| i.path == path)
        .map(|i| t(i.label))
        .unwrap_or_default();
    ui::WebHandoff::build(title, t("desktop.shell.notOnDesktopBody"), &path, cx)
}

fn settings_sidebar() -> Vec<NavSection> {
    let biz = Guard::Perm("hub:business:settings:view");
    vec![
        NavSection {
            title: None,
            items: vec![NavItem::new(
                "common.nav.settings",
                "/settings",
                IconName::Settings,
                Guard::SignedIn,
            )],
        },
        NavSection {
            title: Some("settingsCenter.groups.account.title"),
            items: vec![
                NavItem::new(
                    "common.nav.account",
                    "/settings/account",
                    IconName::User,
                    Guard::SignedIn,
                ),
                NavItem::new(
                    "common.nav.security",
                    "/security",
                    IconName::Shield,
                    Guard::SignedIn,
                ),
                NavItem::new(
                    "common.nav.notifications",
                    "/settings/notifications",
                    IconName::Bell,
                    Guard::SignedIn,
                ),
                NavItem::new(
                    "common.nav.businesses",
                    "/settings/businesses",
                    IconName::Building2,
                    biz,
                ),
            ],
        },
        NavSection {
            title: Some("settingsCenter.groups.business.title"),
            items: vec![
                NavItem::new(
                    "common.nav.general",
                    "/settings/general",
                    IconName::Building2,
                    biz,
                ),
                NavItem::new(
                    "common.nav.industry",
                    "/settings/industry",
                    IconName::Briefcase,
                    biz,
                ),
                NavItem::new(
                    "common.nav.aiUsage",
                    "/settings/ai",
                    IconName::Sparkles,
                    biz,
                ),
                NavItem::new(
                    "common.nav.billing",
                    "/settings/billing",
                    IconName::CreditCard,
                    Guard::Perm("hub:billing:view"),
                ),
                NavItem::new(
                    "common.nav.apiKeys",
                    "/api-keys",
                    IconName::KeyRound,
                    Guard::Custom(can_api_keys),
                ),
                NavItem::new(
                    "common.nav.customDomain",
                    "/settings/domain",
                    IconName::Globe,
                    biz,
                ),
                NavItem::new(
                    "common.nav.emailSettings",
                    "/settings/email",
                    IconName::Mail,
                    biz,
                ),
            ],
        },
        NavSection {
            title: Some("common.portal.workspace"),
            items: vec![
                NavItem::new(
                    "common.nav.team",
                    "/team",
                    IconName::Users,
                    Guard::Perm("hub:team:view"),
                ),
                NavItem::new(
                    "common.nav.groups",
                    "/team/groups",
                    IconName::Folder,
                    Guard::Perm("hub:groups:manage"),
                ),
                NavItem::new(
                    "common.nav.roles",
                    "/roles",
                    IconName::ShieldCheck,
                    Guard::Custom(can_roles),
                ),
                NavItem::new(
                    "common.nav.auditLog",
                    "/audit",
                    IconName::ScrollText,
                    Guard::Custom(can_audit),
                ),
                NavItem::new(
                    "common.nav.extensions",
                    "/extensions",
                    IconName::Blocks,
                    biz,
                ),
                NavItem::new(
                    "desktopWorkspace.nav.inbox",
                    "/notifications",
                    IconName::Inbox,
                    Guard::SignedIn,
                ),
                NavItem::new(
                    "common.nav.helpCenter",
                    "/help",
                    IconName::CircleQuestionMark,
                    Guard::SignedIn,
                ),
            ],
        },
        NavSection {
            title: Some("settingsCenter.groups.apps.title"),
            items: vec![
                NavItem::new(
                    "common.nav.recruitSettings",
                    "/settings/recruit",
                    IconName::UserPlus,
                    Guard::App("recruit"),
                ),
                NavItem::new(
                    "common.nav.hrPayrollSettings",
                    "/settings/hr/payroll-config",
                    IconName::CreditCard,
                    Guard::App("hr"),
                ),
                NavItem::new(
                    "common.nav.hrLeaveSettings",
                    "/settings/hr/leave-policy",
                    IconName::Users,
                    Guard::App("hr"),
                ),
                NavItem::new(
                    "common.nav.hrSettings",
                    "/settings/hr",
                    IconName::IdCard,
                    Guard::App("hr"),
                ),
                NavItem::new(
                    "common.nav.financeSettings",
                    "/settings/finance",
                    IconName::Landmark,
                    Guard::App("finance"),
                ),
                NavItem::new(
                    "common.nav.erpSettings",
                    "/settings/erp",
                    IconName::Package,
                    Guard::App("erp"),
                ),
                NavItem::new(
                    "common.nav.crmSettings",
                    "/settings/crm",
                    IconName::Contact,
                    Guard::App("crm"),
                ),
                NavItem::new(
                    "common.nav.flowSettings",
                    "/settings/flow",
                    IconName::Waypoints,
                    Guard::Custom(can_flow_settings),
                ),
                NavItem::new(
                    "common.nav.insightsSettings",
                    "/settings/insights",
                    IconName::ChartLine,
                    Guard::Custom(can_insights_settings),
                ),
            ],
        },
    ]
}

fn redirect(pattern: &'static str, to: &'static str) -> RouteSpec {
    let build: rtylr_ui::module::BuildPage = match to {
        "/settings/billing" => |_, _, cx| Redirect::build("/settings/billing", cx),
        "/extensions" => |_, _, cx| Redirect::build("/extensions", cx),
        "/settings/notifications" => |_, _, cx| Redirect::build("/settings/notifications", cx),
        "/automations/webhooks" => |_, _, cx| Redirect::build("/automations/webhooks", cx),
        "/team/groups?create=1" => |_, _, cx| Redirect::build("/team/groups?create=1", cx),
        "/caret" => |_, _, cx| Redirect::build("/caret", cx),
        _ => |_, _, cx| Redirect::build("/settings", cx),
    };
    RouteSpec::new(pattern, Guard::SignedIn, build)
}

fn settings_routes() -> Vec<RouteSpec> {
    vec![
        redirect("/billing", "/settings/billing"),
        redirect("/settings/subscription", "/settings/billing"),
        redirect("/settings/store", "/extensions"),
        redirect("/settings/addons", "/extensions"),
        redirect("/settings/integrations", "/extensions"),
        redirect("/store", "/extensions"),
        redirect("/integrations", "/extensions"),
        redirect("/notifications/settings", "/settings/notifications"),
        redirect("/team/groups/new", "/team/groups?create=1"),
        RouteSpec::new("/roles", Guard::Custom(can_roles), |m, w, cx| {
            let create = m.query("create") == Some("1");
            cx.new(|cx| roles::RolesPage::new(create, w, cx)).into()
        }),
        RouteSpec::new("/audit", Guard::Custom(can_audit), |_, w, cx| {
            cx.new(|cx| audit::AuditPage::new(w, cx)).into()
        }),
        RouteSpec::new("/team", Guard::Perm("hub:team:view"), |_, w, cx| {
            cx.new(|cx| team::list::TeamPage::new(w, cx)).into()
        }),
        RouteSpec::new(
            "/team/invite",
            Guard::Perm("hub:team:invite"),
            |_, w, cx| cx.new(|cx| team::invite::InvitePage::new(w, cx)).into(),
        ),
        RouteSpec::new(
            "/team/groups",
            Guard::Perm("hub:groups:manage"),
            |m, w, cx| {
                let create = m.query("create") == Some("1");
                cx.new(|cx| team::groups::GroupsPage::new(create, w, cx))
                    .into()
            },
        ),
        RouteSpec::new(
            "/team/groups/:id",
            Guard::Perm("hub:groups:manage"),
            |m, w, cx| {
                let id = m.id("id");
                cx.new(|cx| team::group_detail::GroupDetailPage::new(id, w, cx))
                    .into()
            },
        ),
        RouteSpec::new("/team/:id", Guard::Perm("hub:team:view"), |m, w, cx| {
            let id = m.id("id");
            cx.new(|cx| team::member::MemberPage::new(id, w, cx)).into()
        }),
    ]
}

fn automation_routes() -> Vec<RouteSpec> {
    vec![redirect("/webhooks", "/automations/webhooks")]
}

fn caret_routes() -> Vec<RouteSpec> {
    vec![redirect("/chat", "/caret")]
}
