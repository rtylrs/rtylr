//! Top-level view: sign-in, profile bootstrap, then the shell. Also bridges
//! session events from the HTTP client's threads onto the UI thread.

use crate::login::{LoginView, SignedIn};
use crate::shell::Shell;
use futures::StreamExt as _;
use gpui_kit::component::ActiveTheme as _;
use rtylr_api::contracts::hub::user::v1::UserServiceClient;
use rtylr_api::SessionEvent;
use rtylr_core::access::CurrentUser;
use rtylr_core::secrets;
use rtylr_ui::prelude::*;
use rtylr_ui::state::AppState;

enum Stage {
    Login(Entity<LoginView>),
    Loading,
    LoadFailed(ApiError),
    Ready(Entity<Shell>),
}

pub struct Workspace {
    stage: Stage,
    _load: Option<Task<()>>,
    _events: Task<()>,
    _update: Option<Task<()>>,
    _subs: Vec<Subscription>,
}

impl Workspace {
    pub fn new(window: &mut Window, cx: &mut Context<Self>) -> Self {
        let (tx, mut rx) = futures::channel::mpsc::unbounded::<SessionEvent>();
        client(cx).on_session_event(move |e| {
            let _ = tx.unbounded_send(e);
        });
        let events = cx.spawn_in(window, async move |this, cx| {
            while let Some(event) = rx.next().await {
                if this
                    .update_in(cx, |ws, window, cx| ws.on_session_event(event, window, cx))
                    .is_err()
                {
                    break;
                }
            }
        });
        let mut ws = Self {
            stage: Stage::Loading,
            _load: None,
            _events: events,
            _update: (!cfg!(debug_assertions)).then(|| Self::check_for_update(window, cx)),
            _subs: vec![],
        };
        if let Some(user) = preview_user() {
            cx.global_mut::<AppState>().user = Some(user);
            ws.stage = Stage::Ready(cx.new(|cx| Shell::new(window, cx)));
        } else if client(cx).is_signed_in() {
            ws.load_profile(window, cx);
        } else {
            ws.show_login(window, cx);
        }
        ws
    }

    fn check_for_update(window: &mut Window, cx: &mut Context<Self>) -> Task<()> {
        spawn_blocking(
            window,
            cx,
            crate::updater::check_and_download,
            |_, result, window, cx| {
                let update = match result {
                    Ok(Some(update)) => update,
                    Ok(None) => return,
                    Err(e) => {
                        log::warn!("update check failed: {e}");
                        return;
                    }
                };
                let title = t_args("desktop.update.ready", &[("version", &update.version)]);
                let answers = [t("desktop.update.restart"), t("desktop.update.later")];
                let answers: Vec<&str> = answers.iter().map(String::as_str).collect();
                let choice = window.prompt(
                    PromptLevel::Info,
                    &title,
                    update.notes.as_deref(),
                    &answers,
                    cx,
                );
                cx.spawn_in(window, async move |_, cx| {
                    if choice.await.ok() != Some(0) {
                        return;
                    }
                    let _ =
                        cx.update(
                            |window, cx| match crate::updater::install(&update.artifact) {
                                Ok(()) => cx.quit(),
                                Err(reason) => notify::error(
                                    window,
                                    t_args("desktop.update.failed", &[("reason", &reason)]),
                                    cx,
                                ),
                            },
                        );
                })
                .detach();
            },
        )
    }

    fn show_login(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        cx.global_mut::<AppState>().user = None;
        let login = cx.new(|cx| LoginView::new(window, cx));
        self._subs = vec![
            cx.subscribe_in(&login, window, |ws, _, _: &SignedIn, window, cx| {
                ws.load_profile(window, cx);
            }),
        ];
        self.stage = Stage::Login(login);
        cx.notify();
    }

    fn load_profile(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.stage = Stage::Loading;
        self._load = Some(spawn_api_in(
            window,
            cx,
            |c| UserServiceClient(c).get_me(),
            |ws, result: Result<CurrentUser, ApiError>, window, cx| match result {
                Ok(user) => {
                    cx.global_mut::<AppState>().user = Some(user);
                    cx.refresh_windows();
                    let shell = cx.new(|cx| Shell::new(window, cx));
                    ws.stage = Stage::Ready(shell);
                }
                Err(ApiError::SessionEnded) => ws.sign_out_locally(window, cx),
                Err(e) => ws.stage = Stage::LoadFailed(e),
            },
        ));
        cx.notify();
    }

    fn on_session_event(
        &mut self,
        event: SessionEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        match event {
            SessionEvent::TokensChanged(tokens) => secrets::save_tokens(&tokens),
            SessionEvent::Ended => {
                notify::info(window, t("desktop.errors.sessionEnded"), cx);
                self.sign_out_locally(window, cx);
            }
            SessionEvent::MfaRequired => notify::error(window, t("desktop.errors.mfaRequired"), cx),
            SessionEvent::BusinessMismatch { .. } => {
                notify::error(window, t("desktop.errors.businessMismatch"), cx);
                self.load_profile(window, cx);
            }
        }
    }

    fn sign_out_locally(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        secrets::clear_tokens();
        client(cx).set_tokens(None);
        self.show_login(window, cx);
    }

    /// Revokes the refresh token server-side, then forgets the session.
    pub fn sign_out(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let refresh = client(cx).tokens().and_then(|t| t.refresh);
        if let Some(refresh_token) = refresh {
            let c = client(cx);
            cx.background_spawn(async move {
                use rtylr_api::contracts::common::auth::v1::{
                    AuthServiceClient, RevokeSessionRequest,
                };
                let _ = AuthServiceClient(&c).revoke(&RevokeSessionRequest { refresh_token });
            })
            .detach();
        }
        self.sign_out_locally(window, cx);
    }
}

/// Debug builds only: `RTYLR_PREVIEW=1` opens the shell as a synthetic owner
/// with every app, without a session, so layouts can be checked without
/// credentials. Data requests fail and render their error states.
fn preview_user() -> Option<CurrentUser> {
    if !cfg!(debug_assertions) || std::env::var_os("RTYLR_PREVIEW").is_none() {
        return None;
    }
    use rtylr_core::access::{EffectiveAccess, APP_IDS};
    Some(CurrentUser {
        id: 1.into(),
        email: "preview@example.com".into(),
        full_name: "Preview Owner".into(),
        business_id: 1.into(),
        business_name: "Preview Business".into(),
        onboarded: true,
        effective_access: Some(EffectiveAccess {
            business_id: "1".into(),
            is_owner: true,
            subscribed_apps: APP_IDS.iter().map(|a| a.to_string()).collect(),
            ..Default::default()
        }),
        ..Default::default()
    })
}

impl Render for Workspace {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let body = match &self.stage {
            Stage::Login(view) => view.clone().into_any_element(),
            Stage::Ready(shell) => shell.clone().into_any_element(),
            Stage::Loading => v_flex()
                .size_full()
                .justify_center()
                .child(widgets::loading_state(cx))
                .into_any_element(),
            Stage::LoadFailed(e) => v_flex()
                .size_full()
                .justify_center()
                .child(widgets::error_state(
                    e,
                    cx.listener(|ws, _, window, cx| ws.load_profile(window, cx)),
                    cx,
                ))
                .into_any_element(),
        };
        div()
            .size_full()
            .on_action(
                cx.listener(|ws, _: &crate::pages::SignOut, window, cx| ws.sign_out(window, cx)),
            )
            .on_action(cx.listener(|ws, _: &rtylr_ui::ReloadSession, window, cx| {
                rtylr_ui::state::client(cx).set_tokens(rtylr_ui::state::client(cx).tokens());
                ws.load_profile(window, cx)
            }))
            .bg(cx.theme().background)
            .text_color(cx.theme().foreground)
            .child(body)
    }
}
