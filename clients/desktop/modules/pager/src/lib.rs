use rtylr_ui::prelude::*;

pub fn module() -> ModuleSpec {
    ModuleSpec {
        id: "pager",
        prefixes: &["/pager"],
        rail: Some(RailEntry {
            label: "appNames.short.rennili",
            icon: IconName::BellRing,
            order: 90,
            bottom: false,
            guard: Guard::SignedIn,
            home: |_| Some("/pager".into()),
        }),
        sidebar: vec![],
        routes: vec![],
        immersive: false,
    }
}
