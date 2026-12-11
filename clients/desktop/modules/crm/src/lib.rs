//! CRM: customers, sales, campaigns, segments, templates, loyalty and
//! feedback. Port of `clients/app/src/modules/crm`; routes and guards mirror
//! its `routes.tsx` and `navigation.ts`.

// API adapters and models land ahead of the screens that use them while this
// module is being ported; drop this once every screen is wired to a route.
#![allow(dead_code)]
mod access;
mod api;
mod campaigns;
mod customers;
mod dashboard;
mod feedback;
mod kit;
mod loyalty;
mod sales;
mod segments;
mod settings;
mod templates;
mod tiers;

use access as g;
use rtylr_ui::prelude::*;

/// Sends `/crm/...` aliases on to their real path, replacing the history entry.
struct Redirect;

impl Render for Redirect {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        widgets::loading_state(cx)
    }
}

fn redirect(to: String, cx: &mut App) -> AnyView {
    cx.new(|cx: &mut Context<Redirect>| {
        cx.defer(move |cx| router::replace(to, cx));
        Redirect
    })
    .into()
}

fn home(m: &RouteMatch, window: &mut Window, cx: &mut App) -> AnyView {
    let target = access::crm_home(effective_access(cx));
    if target == "/crm" {
        dashboard::page(m, window, cx)
    } else {
        redirect(target, cx)
    }
}

fn nav(
    label: &'static str,
    path: &'static str,
    icon: IconName,
    guard: fn(Option<&rtylr_core::access::EffectiveAccess>) -> bool,
) -> NavItem {
    NavItem::new(label, path, icon, Guard::Custom(guard))
}

pub fn module() -> ModuleSpec {
    use Guard::Custom as C;
    ModuleSpec {
        id: "crm",
        prefixes: &["/crm", "/settings/crm"],
        rail: Some(RailEntry {
            label: "appNames.short.crm",
            icon: IconName::Users,
            order: 30,
            bottom: false,
            guard: Guard::App("crm"),
            home: |a| Some(access::crm_home(a)),
        }),
        sidebar: vec![
            NavSection {
                title: None,
                items: vec![nav(
                    "crmNav.dashboard",
                    "/crm",
                    IconName::LayoutDashboard,
                    g::g_home,
                )],
            },
            NavSection {
                title: Some("crmNav.sections.sales"),
                items: vec![
                    nav(
                        "crmNav.leads",
                        "/crm/sales/leads",
                        IconName::Contact,
                        g::g_sales_leads,
                    ),
                    nav("crmNav.deals", "/crm/sales", IconName::Kanban, g::g_sales),
                    nav(
                        "crmNav.tasks",
                        "/crm/sales/tasks",
                        IconName::ListTodo,
                        g::g_sales_tasks,
                    ),
                    nav(
                        "crmNav.contracts",
                        "/crm/sales/contracts",
                        IconName::FilePenLine,
                        g::g_sales_contracts,
                    ),
                ],
            },
            NavSection {
                title: Some("crmNav.sections.customers"),
                items: vec![nav(
                    "crmNav.customers",
                    "/crm/customers",
                    IconName::Users,
                    g::g_customers,
                )],
            },
            NavSection {
                title: Some("crmNav.sections.marketing"),
                items: vec![
                    nav(
                        "crmNav.campaigns",
                        "/crm/campaigns",
                        IconName::Megaphone,
                        g::g_campaigns,
                    ),
                    nav(
                        "crmNav.segments",
                        "/crm/segments",
                        IconName::Funnel,
                        g::g_segments,
                    ),
                    nav(
                        "crmNav.templates",
                        "/crm/templates",
                        IconName::FileText,
                        g::g_templates,
                    ),
                ],
            },
            NavSection {
                title: Some("crmNav.sections.retention"),
                items: vec![
                    nav(
                        "crmNav.loyalty",
                        "/crm/loyalty",
                        IconName::Gift,
                        g::g_loyalty,
                    ),
                    nav(
                        "crmNav.feedback",
                        "/crm/feedback",
                        IconName::MessageSquare,
                        g::g_feedback,
                    ),
                ],
            },
        ],
        routes: vec![
            RouteSpec::new("/crm", C(g::g_home), home),
            RouteSpec::new("/crm/customers", C(g::g_customers), customers::list::page),
            RouteSpec::new(
                "/crm/customers/new",
                C(g::g_customers_new),
                customers::create::page,
            ),
            RouteSpec::new(
                "/crm/customers/import",
                C(g::g_customers_import),
                customers::import::page,
            ),
            RouteSpec::new(
                "/crm/customers/merge",
                C(g::g_customers_merge),
                customers::merge::page,
            ),
            RouteSpec::new(
                "/crm/customers/:id",
                C(g::g_customers),
                customers::profile::page,
            ),
            RouteSpec::new("/crm/loyalty", C(g::g_loyalty), loyalty::overview::page),
            RouteSpec::new(
                "/crm/loyalty/members",
                C(g::g_loyalty),
                loyalty::members::page,
            ),
            RouteSpec::new(
                "/crm/loyalty/rewards",
                C(g::g_loyalty),
                loyalty::rewards::page,
            ),
            RouteSpec::new(
                "/crm/loyalty/tiers",
                C(g::g_loyalty),
                loyalty::tiers_page::page,
            ),
            RouteSpec::new("/crm/campaigns", C(g::g_campaigns), campaigns::list::page),
            RouteSpec::new(
                "/crm/campaigns/email",
                C(g::g_campaigns_editor),
                campaigns::editor::email_page,
            ),
            RouteSpec::new(
                "/crm/campaigns/sms",
                C(g::g_campaigns_editor),
                campaigns::editor::sms_page,
            ),
            RouteSpec::new(
                "/crm/campaigns/:id",
                C(g::g_campaigns),
                campaigns::detail::page,
            ),
            RouteSpec::new("/crm/segments", C(g::g_segments), segments::list::page),
            RouteSpec::new(
                "/crm/segments/new",
                C(g::g_segments_new),
                segments::builder::page,
            ),
            RouteSpec::new(
                "/crm/segments/:id",
                C(g::g_segments),
                segments::detail::page,
            ),
            // Automations live in the standalone tool, as on the web.
            RouteSpec::new("/crm/automations", Guard::App("crm"), |_, _, cx| {
                redirect("/automations".into(), cx)
            }),
            RouteSpec::new("/crm/automations/new", Guard::App("crm"), |m, _, cx| {
                let to = match m.query("id") {
                    Some(id) => format!("/automations/new?id={id}"),
                    None => "/automations/new".into(),
                };
                redirect(to, cx)
            }),
            RouteSpec::new("/crm/templates", C(g::g_templates), templates::page),
            RouteSpec::new("/crm/feedback", C(g::g_feedback), feedback::page),
            RouteSpec::new("/crm/settings", Guard::App("crm"), |_, _, cx| {
                redirect("/settings/crm".into(), cx)
            }),
            RouteSpec::new("/settings/crm", C(g::g_settings), settings::page),
            RouteSpec::new("/crm/sales", C(g::g_sales), sales::deals::page),
            RouteSpec::new("/crm/sales/deals", C(g::g_sales), sales::deals::page),
            RouteSpec::new(
                "/crm/sales/deals/:id",
                C(g::g_sales),
                sales::deal_detail::page,
            ),
            RouteSpec::new("/crm/sales/leads", C(g::g_sales_leads), sales::leads::page),
            RouteSpec::new(
                "/crm/sales/leads/import",
                C(g::g_lead_import),
                sales::lead_import::page,
            ),
            RouteSpec::new(
                "/crm/sales/leads/call",
                C(g::g_sales_leads),
                sales::call::page,
            ),
            RouteSpec::new(
                "/crm/sales/leads/:id",
                C(g::g_sales_leads),
                sales::lead_detail::page,
            ),
            RouteSpec::new("/crm/sales/tasks", C(g::g_sales_tasks), sales::tasks::page),
            RouteSpec::new(
                "/crm/sales/pipelines",
                C(g::g_sales),
                sales::pipelines::page,
            ),
            RouteSpec::new(
                "/crm/sales/contracts",
                C(g::g_sales_contracts),
                sales::contracts::page,
            ),
            RouteSpec::new("/crm/*", Guard::App("crm"), |_, _, cx| {
                redirect("/crm".into(), cx)
            }),
        ],
        immersive: false,
    }
}
