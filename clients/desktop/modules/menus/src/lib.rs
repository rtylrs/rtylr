// API adapters and models land ahead of the screens that use them while this
// module is being ported; drop this once every screen is wired to a route.
#![allow(dead_code)]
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
