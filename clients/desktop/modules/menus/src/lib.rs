mod api;
mod config;
mod logic;
mod order_model;
mod qr;

use rtylr_ui::prelude::*;

pub fn module() -> ModuleSpec {
    ModuleSpec {
        id: "menus",
        prefixes: &["/menus"],
        rail: Some(RailEntry {
            label: "appNames.short.menu",
            icon: IconName::BookOpen,
            order: 70,
            bottom: false,
            guard: Guard::App("menu"),
            home: |_| Some("/menus".into()),
        }),
        sidebar: vec![],
        routes: vec![],
        immersive: false,
    }
}
