//! Shared GPUI layer for the RTYLR desktop app. See `clients/desktop/AGENTS.md`
//! for how module crates use it.

pub mod load;

gpui_kit::actions!(
    rtylr,
    [
        /// Re-fetches the signed-in user and rebuilds the shell, e.g. after a
        /// business switch installed a new token. Dispatch with
        /// `window.dispatch_action(Box::new(ReloadSession), cx)`.
        ReloadSession
    ]
);
pub mod module;
pub mod notify;
pub mod router;
pub mod state;
pub mod table;
pub mod widgets;

pub use load::{error_message, spawn_api, spawn_api_in, spawn_blocking, Loadable};
pub use module::{Guard, IconName, ModuleSpec, NavItem, NavSection, RailEntry, RouteSpec};
pub use router::{navigate, RouteMatch};
pub use rtylr_core::{format, t, t_args, t_count};

/// Everything a module page usually needs.
pub mod prelude {
    pub use crate::load::{error_message, spawn_api, spawn_api_in, spawn_blocking, Loadable};
    pub use crate::module::{
        Guard, IconName, ModuleSpec, NavItem, NavSection, RailEntry, RouteSpec,
    };
    pub use crate::router::{navigate, RouteMatch};
    pub use crate::state::{can, can_any, client, effective_access, has_app, settings, user};
    pub use crate::table::{
        on_row_activate, record_table, set_rows, table_view, ColumnDef, RecordTable,
    };
    pub use crate::widgets::{self, Tone};
    pub use crate::{notify, router};
    pub use gpui_kit::base::{
        Disableable as _, LogicalStyledExt as _, Selectable as _, StyledExt as _,
    };
    pub use gpui_kit::component::{h_flex, v_flex, ActiveTheme as _, Sizable as _};
    pub use gpui_kit::prelude::FluentBuilder as _;
    pub use gpui_kit::*;
    pub use rtylr_api::{contracts, ApiError, Int64};
    pub use rtylr_core::{format, t, t_args, t_count};
}
