//! Flow's keyboard shortcuts (the web's `useKeyboardShortcuts`): `c` opens
//! quick create, `/` focuses the page search, and `g` chords jump between
//! screens. They are scoped to Flow pages and never fire while typing.

use gpui_kit::{actions, App, KeyBinding};
use std::sync::atomic::{AtomicBool, Ordering};

pub const CONTEXT: &str = "FlowPage";
const SCOPE: &str = "FlowPage && !Input";

actions!(
    flow,
    [
        NewTask,
        FocusSearch,
        GoInbox,
        GoMyTasks,
        GoCalendar,
        GoTimeline,
        GoRoadmap,
        GoInsights,
        GoCycles,
        GoTriage,
        GoToday
    ]
);

/// Binds the shortcuts once per process; pages call it when built because a
/// module has no startup hook.
pub fn ensure(cx: &mut App) {
    static BOUND: AtomicBool = AtomicBool::new(false);
    if BOUND.swap(true, Ordering::SeqCst) {
        return;
    }
    cx.bind_keys([
        KeyBinding::new("c", NewTask, Some(SCOPE)),
        KeyBinding::new("/", FocusSearch, Some(SCOPE)),
        KeyBinding::new("g i", GoInbox, Some(SCOPE)),
        KeyBinding::new("g m", GoMyTasks, Some(SCOPE)),
        KeyBinding::new("g c", GoCalendar, Some(SCOPE)),
        KeyBinding::new("g t", GoTimeline, Some(SCOPE)),
        KeyBinding::new("g r", GoRoadmap, Some(SCOPE)),
        KeyBinding::new("g s", GoInsights, Some(SCOPE)),
        KeyBinding::new("g y", GoCycles, Some(SCOPE)),
        KeyBinding::new("g x", GoTriage, Some(SCOPE)),
        KeyBinding::new("g f", GoToday, Some(SCOPE)),
    ]);
}
