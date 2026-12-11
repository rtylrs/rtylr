//! Flow ("Work"): tasks, projects, planning and time.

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
