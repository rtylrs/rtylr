//! Flow ("Work"): tasks, projects, planning and time.

// API adapters and models land ahead of the screens that use them while this
// module is being ported; drop this once every screen is wired to a route.
#![allow(dead_code)]
mod api;
mod keys;
mod model;
mod pages;
mod routes;
mod ui;

use rtylr_ui::prelude::*;

pub fn module() -> ModuleSpec {
    ModuleSpec {
        id: "flow",
        prefixes: &["/flow", "/settings/flow"],
        rail: Some(RailEntry {
            label: "appNames.short.flow",
            icon: IconName::Workflow,
            order: 20,
            bottom: false,
            guard: Guard::App("flow"),
            home: routes::home,
        }),
        sidebar: routes::sidebar(),
        routes: routes::routes(),
        immersive: false,
    }
}
