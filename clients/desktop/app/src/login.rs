//! Native email/password sign-in against `common/auth/v1/login`. The web
//! signs in through cookies on sso.rtylr.com, which a desktop app can't share.

use gpui_kit::component::{
    button::{Button, ButtonVariants as _},
    input::{Input, InputEvent, InputState},
};
use rtylr_api::contracts::common::auth::v1::{AuthServiceClient, LoginRequest};
use rtylr_api::Tokens;
use rtylr_ui::prelude::*;

pub struct SignedIn;
impl EventEmitter<SignedIn> for LoginView {}

pub struct LoginView {
    email: Entity<InputState>,
    password: Entity<InputState>,
    submitting: bool,
    error: Option<SharedString>,
    _task: Option<Task<()>>,
    _subs: Vec<Subscription>,
}

impl LoginView {
    pub fn new(window: &mut Window, cx: &mut Context<Self>) -> Self {
        let email = cx.new(|cx| InputState::new(window, cx).placeholder("name@company.com"));
        let password = cx.new(|cx| InputState::new(window, cx).masked(true));
        let submit_on_enter = |this: &mut Self,
                               _: &Entity<InputState>,
                               e: &InputEvent,
                               window: &mut Window,
                               cx: &mut Context<Self>| {
            if matches!(e, InputEvent::PressEnter { .. }) {
                this.submit(window, cx);
            }
        };
        let subs = vec![
            cx.subscribe_in(&email, window, submit_on_enter),
            cx.subscribe_in(&password, window, submit_on_enter),
        ];
        email.update(cx, |i, cx| i.focus(window, cx));
        Self {
            email,
            password,
            submitting: false,
            error: None,
            _task: None,
            _subs: subs,
        }
    }

    fn submit(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.submitting {
            return;
        }
        let email = self.email.read(cx).value().trim().to_string();
        let password = self.password.read(cx).value().to_string();
        if email.is_empty() || password.is_empty() {
            self.error = Some(t("desktop.login.missingFields").into());
            cx.notify();
            return;
        }
        self.submitting = true;
        self.error = None;
        cx.notify();
        self._task = Some(spawn_api_in(
            window,
            cx,
            move |c| {
                let res = AuthServiceClient(c).login(&LoginRequest { email, password })?;
                let tokens = Tokens {
                    access: res.token,
                    refresh: (!res.refresh_token.is_empty()).then_some(res.refresh_token),
                };
                c.set_tokens(Some(tokens.clone()));
                Ok(tokens)
            },
            |this, result, _, cx| {
                this.submitting = false;
                match result {
                    Ok(tokens) => {
                        rtylr_core::secrets::save_tokens(&tokens);
                        cx.emit(SignedIn);
                    }
                    Err(e) => this.error = Some(error_message(&e).into()),
                }
            },
        ));
    }
}

impl Render for LoginView {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let portal = "https://sso.rtylr.com";
        v_flex()
            .size_full()
            .items_center()
            .justify_center()
            .bg(cx.theme().muted)
            .child(
                widgets::card(cx)
                    .w(px(400.))
                    .p_8()
                    .gap_4()
                    .child(
                        div()
                            .text_2xl()
                            .font_semibold()
                            .text_start(cx)
                            .child(t("desktop.login.title")),
                    )
                    .child(widgets::muted(t("desktop.login.subtitle"), cx))
                    .when_some(self.error.clone(), |this, e| {
                        this.child(widgets::inline_error(e, cx))
                    })
                    .child(widgets::field(
                        t("desktop.login.email"),
                        Input::new(&self.email),
                        None,
                        cx,
                    ))
                    .child(widgets::field(
                        t("desktop.login.password"),
                        Input::new(&self.password),
                        None,
                        cx,
                    ))
                    .child(
                        Button::new("sign-in")
                            .primary()
                            .w_full()
                            .loading(self.submitting)
                            .label(if self.submitting {
                                t("desktop.login.submitting")
                            } else {
                                t("desktop.login.submit")
                            })
                            .on_click(cx.listener(|this, _, window, cx| this.submit(window, cx))),
                    )
                    .child(
                        Button::new("forgot")
                            .ghost()
                            .small()
                            .label(t("desktop.login.forgotPassword"))
                            .on_click(move |_, _, cx| cx.open_url(portal)),
                    )
                    .child(widgets::muted(t("desktop.login.noGoogle"), cx).text_xs()),
            )
    }
}
