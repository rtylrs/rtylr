//! How a feature crate plugs into the shell: an app-rail entry, its sidebar
//! and its routes. Each module crate exposes `pub fn module() -> ModuleSpec`.

use crate::router::{match_pattern, RouteMatch};
use gpui_kit::{AnyView, App, Window};
use rtylr_core::access::{self, EffectiveAccess};

pub use gpui_kit::assets::IconName;

/// Who may see a nav item or open a route. Mirrors the web route guards; the
/// server still authorizes each request.
#[derive(Clone, Copy)]
pub enum Guard {
    Always,
    /// Signed in with any licensed app or privileged role.
    SignedIn,
    App(&'static str),
    Perm(&'static str),
    AnyPerm(&'static [&'static str]),
    Privileged,
    Custom(fn(Option<&EffectiveAccess>) -> bool),
}

impl Guard {
    pub fn allows(self, a: Option<&EffectiveAccess>) -> bool {
        match self {
            Guard::Always => true,
            Guard::SignedIn => a.is_some(),
            Guard::App(app) => access::has_app(a, app),
            Guard::Perm(p) => access::can(a, p),
            Guard::AnyPerm(ps) => access::can_any(a, ps),
            Guard::Privileged => access::is_privileged(a),
            Guard::Custom(f) => f(a),
        }
    }
}

pub type BuildPage = fn(&RouteMatch, &mut Window, &mut App) -> AnyView;

pub struct RouteSpec {
    pub pattern: &'static str,
    pub guard: Guard,
    pub build: BuildPage,
}

impl RouteSpec {
    pub const fn new(pattern: &'static str, guard: Guard, build: BuildPage) -> Self {
        Self {
            pattern,
            guard,
            build,
        }
    }
}

pub struct NavItem {
    /// Translation key for the label.
    pub label: &'static str,
    pub path: &'static str,
    pub icon: IconName,
    pub guard: Guard,
}

impl NavItem {
    pub fn new(label: &'static str, path: &'static str, icon: IconName, guard: Guard) -> Self {
        Self {
            label,
            path,
            icon,
            guard,
        }
    }
}

pub struct NavSection {
    /// Translation key for the heading; `None` for an untitled group.
    pub title: Option<&'static str>,
    pub items: Vec<NavItem>,
}

pub struct RailEntry {
    /// Translation key for the label.
    pub label: &'static str,
    pub icon: IconName,
    /// Lower comes first; the web order is home 0, insights 10, flow 20,
    /// crm 30, erp 40, finance 50, hr 60, menu 70, pos 80, pager 90,
    /// automations 100; caret and settings sit at the bottom.
    pub order: u32,
    pub bottom: bool,
    pub guard: Guard,
    /// Where the rail icon leads for this user; `None` hides the icon.
    pub home: fn(Option<&EffectiveAccess>) -> Option<String>,
}

pub struct ModuleSpec {
    pub id: &'static str,
    /// Path prefixes this module owns; the active module drives the sidebar.
    pub prefixes: &'static [&'static str],
    pub rail: Option<RailEntry>,
    pub sidebar: Vec<NavSection>,
    pub routes: Vec<RouteSpec>,
    /// Full-window modules (the POS register) hide the portal sidebar.
    pub immersive: bool,
}

impl ModuleSpec {
    pub fn owns(&self, path: &str) -> bool {
        let bare = path.split('?').next().unwrap_or(path);
        self.prefixes
            .iter()
            .any(|p| bare == *p || bare.starts_with(&format!("{}/", p.trim_end_matches('/'))))
    }

    pub fn find_route(&self, path: &str) -> Option<(&RouteSpec, RouteMatch)> {
        self.routes
            .iter()
            .find_map(|r| match_pattern(r.pattern, path).map(|m| (r, m)))
    }
}

/// The first route in `items` this user may open.
pub fn first_allowed(items: &[NavItem], a: Option<&EffectiveAccess>) -> Option<String> {
    items
        .iter()
        .find(|i| i.guard.allows(a))
        .map(|i| i.path.to_string())
}
