//! Registered feature modules, in app-rail order.

use gpui_kit::{App, Global};
use rtylr_ui::ModuleSpec;

pub struct Modules(pub Vec<ModuleSpec>);
impl Global for Modules {}

pub fn init(cx: &mut App) {
    let modules = vec![
        crate::pages::module(),
        rtylr_pos::module(),
        rtylr_erp::module(),
        rtylr_finance::module(),
        rtylr_crm::module(),
        rtylr_hr::module(),
        rtylr_flow::module(),
        rtylr_insights::module(),
        rtylr_pager::module(),
        rtylr_menus::module(),
        rtylr_workspace::module(),
        rtylr_workspace::automations_module(),
        rtylr_workspace::caret_module(),
    ];
    cx.set_global(Modules(modules));
}

pub fn all(cx: &App) -> &[ModuleSpec] {
    &cx.global::<Modules>().0
}
