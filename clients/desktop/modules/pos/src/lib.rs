//! The POS register as an immersive desktop module owning `/pos`.

pub mod api;
pub mod config;
pub mod local;
pub mod model;
pub mod queue;
pub mod receipt;
pub mod store;

use rtylr_ui::prelude::*;

pub fn module() -> ModuleSpec {
    ModuleSpec {
        id: "pos",
        prefixes: &["/pos"],
        rail: Some(RailEntry {
            label: "appNames.short.pos",
            icon: IconName::Store,
            order: 80,
            bottom: false,
            guard: Guard::App("pos"),
            home: |_| Some("/pos".into()),
        }),
        sidebar: vec![],
        routes: vec![],
        immersive: true,
    }
}
