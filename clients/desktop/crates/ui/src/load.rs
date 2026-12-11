//! Running blocking API calls off the UI thread and tracking their state.

use crate::state::client;
use gpui_kit::{AppContext as _, Context, Task, Window};
use rtylr_api::{ApiError, Client};

/// State of data a view fetches. `Failed` is never shown as empty: views
/// render it with `widgets::error_state` and a retry.
#[derive(Debug, Clone, Default)]
pub enum Loadable<T> {
    #[default]
    Idle,
    Loading,
    Ready(T),
    Failed(ApiError),
}

impl<T> Loadable<T> {
    pub fn ready(&self) -> Option<&T> {
        match self {
            Loadable::Ready(t) => Some(t),
            _ => None,
        }
    }

    pub fn ready_mut(&mut self) -> Option<&mut T> {
        match self {
            Loadable::Ready(t) => Some(t),
            _ => None,
        }
    }

    pub fn is_loading(&self) -> bool {
        matches!(self, Loadable::Loading)
    }

    pub fn error(&self) -> Option<&ApiError> {
        match self {
            Loadable::Failed(e) => Some(e),
            _ => None,
        }
    }
}

impl<T> From<Result<T, ApiError>> for Loadable<T> {
    fn from(r: Result<T, ApiError>) -> Self {
        match r {
            Ok(t) => Loadable::Ready(t),
            Err(e) => Loadable::Failed(e),
        }
    }
}

/// Runs `call` on the background executor, then `done` on the view.
/// Dropping the returned task cancels delivery; keep it in the view.
pub fn spawn_api<V: 'static, T: Send + 'static>(
    cx: &mut Context<V>,
    call: impl FnOnce(&Client) -> Result<T, ApiError> + Send + 'static,
    done: impl FnOnce(&mut V, Result<T, ApiError>, &mut Context<V>) + 'static,
) -> Task<()> {
    let client = client(cx);
    cx.spawn(async move |this, cx| {
        let result = cx.background_spawn(async move { call(&client) }).await;
        let _ = this.update(cx, |view, cx| {
            done(view, result, cx);
            cx.notify();
        });
    })
}

/// Like [`spawn_api`] but `done` also gets the window, for toasts and dialogs.
pub fn spawn_api_in<V: 'static, T: Send + 'static>(
    window: &Window,
    cx: &mut Context<V>,
    call: impl FnOnce(&Client) -> Result<T, ApiError> + Send + 'static,
    done: impl FnOnce(&mut V, Result<T, ApiError>, &mut Window, &mut Context<V>) + 'static,
) -> Task<()> {
    let client = client(cx);
    cx.spawn_in(window, async move |this, cx| {
        let result = cx.background_spawn(async move { call(&client) }).await;
        let _ = this.update_in(cx, |view, window, cx| {
            done(view, result, window, cx);
            cx.notify();
        });
    })
}

/// Runs blocking non-API work (hardware, files) off the UI thread.
pub fn spawn_blocking<V: 'static, T: Send + 'static>(
    window: &Window,
    cx: &mut Context<V>,
    work: impl FnOnce() -> T + Send + 'static,
    done: impl FnOnce(&mut V, T, &mut Window, &mut Context<V>) + 'static,
) -> Task<()> {
    cx.spawn_in(window, async move |this, cx| {
        let result = cx.background_spawn(async move { work() }).await;
        let _ = this.update_in(cx, |view, window, cx| {
            done(view, result, window, cx);
            cx.notify();
        });
    })
}

/// Localized, user-facing text for an API failure. Prefers the server's own
/// message, which is what the web Portal shows.
pub fn error_message(e: &ApiError) -> String {
    use rtylr_core::t;
    match e {
        ApiError::Network(_) => t("desktop.errors.offline"),
        ApiError::SessionEnded => t("desktop.errors.sessionEnded"),
        ApiError::MfaRequired => t("desktop.errors.mfaRequired"),
        ApiError::BusinessMismatch => t("desktop.errors.businessMismatch"),
        ApiError::Forbidden(m) => m.clone().unwrap_or_else(|| t("desktop.errors.forbidden")),
        ApiError::NotFound(m) => m.clone().unwrap_or_else(|| t("desktop.errors.notFound")),
        ApiError::Http {
            message: Some(m), ..
        } => m.clone(),
        ApiError::Http { .. } | ApiError::Decode(_) | ApiError::Encode(_) => {
            t("desktop.errors.generic")
        }
    }
}
