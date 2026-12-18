//! The register frame every POS route renders in: the sign-in gates
//! (terminal, operator PIN, open register), the top bar with the way back
//! to the Portal, the quick-access rail, keyboard shortcuts, the command
//! palette and the shortcut help.

use crate::config::Feature;
use crate::state::{pos, Gate, Pos, Register};
use crate::ui::{gate, kit};
use gpui_kit::component::{
    button::{Button, ButtonVariants as _},
    input::{Input, InputState},
};
use rtylr_ui::prelude::*;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Screen {
    Register,
    Payment,
    MultiPay,
    Receipt,
    Receipts,
    Split,
    Refund,
    Discount,
    Override,
    Orders,
    Held,
    Tables,
    Kds,
    GiftCards,
    Customers,
    DaySummary,
    CashDrop,
    CloseSession,
    Offline,
    Settings,
    Menu,
    Modifiers,
    Combos,
    QuickEdit,
    Inventory,
    Staff,
}

impl Screen {
    pub fn feature(self) -> Feature {
        match self {
            Screen::Tables => Feature::Tables,
            Screen::Kds => Feature::KitchenDisplay,
            Screen::GiftCards => Feature::GiftCards,
            Screen::Customers => Feature::Customers,
            Screen::CashDrop => Feature::CashDrawer,
            Screen::Modifiers => Feature::Modifiers,
            Screen::Combos => Feature::Combos,
            Screen::QuickEdit | Screen::Inventory => Feature::Inventory,
            _ => Feature::Always,
        }
    }

    /// Everything but the day summary (where a close lands) needs an open
    /// register session.
    fn needs_session(self) -> bool {
        !matches!(self, Screen::DaySummary | Screen::Offline | Screen::Settings)
    }
}

pub struct NavEntry {
    pub screen: Screen,
    pub label: &'static str,
    pub path: &'static str,
    pub icon: IconName,
}

pub fn nav() -> Vec<NavEntry> {
    let e = |screen, label, path, icon| NavEntry { screen, label, path, icon };
    vec![
        e(Screen::Register, "posNav.terminal", "/pos", IconName::ShoppingCart),
        e(Screen::Orders, "posNav.orders", "/pos/orders", IconName::ClipboardList),
        e(Screen::Held, "posNav.heldOrders", "/pos/held-orders", IconName::Pause),
        e(Screen::Tables, "posNav.tables", "/pos/tables", IconName::Utensils),
        e(Screen::Kds, "posNav.kitchen", "/pos/kds", IconName::ChefHat),
        e(Screen::Menu, "posNav.products", "/pos/menu", IconName::LayoutGrid),
        e(Screen::Inventory, "posNav.inventory", "/pos/inventory", IconName::Package),
        e(Screen::Customers, "posNav.customers", "/pos/customer-lookup", IconName::Users),
        e(Screen::GiftCards, "posNav.giftCards", "/pos/gift-cards", IconName::Gift),
        e(Screen::Receipts, "posNav.receipts", "/pos/receipts", IconName::ReceiptText),
        e(Screen::DaySummary, "posNav.day", "/pos/day-summary", IconName::CalendarDays),
        e(Screen::CashDrop, "posNav.cashDrop", "/pos/cash-drop", IconName::Wallet),
        e(Screen::CloseSession, "posNav.closeSession", "/pos/close-session", IconName::Power),
        e(Screen::Offline, "posNav.offline", "/pos/offline", IconName::CloudOff),
        e(Screen::Settings, "common.settings", "/pos/settings", IconName::Settings),
    ]
}

/// Palette-only destinations beyond the rail.
fn extra_commands() -> Vec<NavEntry> {
    let e = |screen, label, path, icon| NavEntry { screen, label, path, icon };
    vec![
        e(Screen::Modifiers, "posNav.modifiers", "/pos/modifiers", IconName::SlidersHorizontal),
        e(Screen::Combos, "posNav.combos", "/pos/combos", IconName::Layers),
        e(Screen::QuickEdit, "desktopPos.nav.quickEdit", "/pos/products/quick", IconName::Tag),
        e(Screen::Override, "desktopPos.nav.manager", "/pos/override", IconName::ShieldCheck),
        e(Screen::Staff, "posNav.staff", "/pos/staff", IconName::UserCog),
    ]
}

pub type Build = fn(&RouteMatch, &mut Window, &mut App) -> AnyView;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum GateKind {
    Location,
    Pin,
    Register,
}

pub struct PosPage {
    pos: Entity<Pos>,
    screen: Screen,
    route: RouteMatch,
    build: Build,
    content: Option<AnyView>,
    gate_view: Option<(GateKind, AnyView)>,
    focus: FocusHandle,
    palette: Entity<InputState>,
    _subs: Vec<Subscription>,
}

impl PosPage {
    pub fn open(screen: Screen, build: Build, m: &RouteMatch, window: &mut Window, cx: &mut App) -> AnyView {
        let route = m.clone();
        cx.new(|cx| {
            let pos = pos(cx);
            let palette = kit::input(window, cx, t("desktopPos.palette.placeholder"));
            let subs = vec![
                cx.observe(&pos, |_, _, cx| cx.notify()),
                kit::on_enter(&palette, window, cx, |this: &mut Self, w, cx| this.run_first_command(w, cx)),
                kit::on_change(&palette, window, cx, |_, _, _| {}),
            ];
            let focus = cx.focus_handle();
            window.focus(&focus, cx);
            Self { pos, screen, route, build, content: None, gate_view: None, focus, palette, _subs: subs }
        })
        .into()
    }

    fn commands(&self, cx: &App) -> Vec<NavEntry> {
        let p = self.pos.read(cx);
        let q = kit::text(&self.palette, cx).to_lowercase();
        nav()
            .into_iter()
            .chain(extra_commands())
            .filter(|e| p.feature(e.screen.feature()))
            .filter(|e| q.is_empty() || t(e.label).to_lowercase().contains(&q))
            .collect()
    }

    fn run_first_command(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(first) = self.commands(cx).into_iter().next() {
            self.close_overlays(window, cx);
            navigate(first.path, cx);
        }
    }

    fn close_overlays(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.pos.update(cx, |p, cx| {
            p.palette_open = false;
            p.help_open = false;
            cx.notify();
        });
        window.focus(&self.focus, cx);
    }

    fn current_order_target(&self, cx: &App) -> String {
        self.pos
            .read(cx)
            .local
            .cart
            .server_order_id
            .map(|i| i.to_string())
            .or_else(|| self.route.param("orderId").map(str::to_string))
            .unwrap_or_else(|| "current".into())
    }

    fn on_key(&mut self, e: &KeyDownEvent, window: &mut Window, cx: &mut Context<Self>) {
        let ks = &e.keystroke;
        let ready = self.pos.read(cx).gate(self.screen.needs_session()).is_none();
        if !ready {
            return;
        }
        let cmd = ks.modifiers.control || ks.modifiers.platform;
        match ks.key.as_str() {
            "k" if cmd => {
                let open = !self.pos.read(cx).palette_open;
                self.pos.update(cx, |p, cx| {
                    p.palette_open = open;
                    p.help_open = false;
                    cx.notify();
                });
                if open {
                    kit::set_text(&self.palette, "", window, cx);
                    self.palette.update(cx, |s, cx| s.focus(window, cx));
                } else {
                    window.focus(&self.focus, cx);
                }
                cx.stop_propagation();
            }
            "f1" => {
                self.pos.update(cx, |p, cx| {
                    p.help_open = !p.help_open;
                    p.palette_open = false;
                    cx.notify();
                });
                cx.stop_propagation();
            }
            "f2" => navigate(format!("/pos/discount/{}", self.current_order_target(cx)), cx),
            "f3" => navigate(format!("/pos/refund/{}", self.current_order_target(cx)), cx),
            "escape" => self.close_overlays(window, cx),
            "enter"
                if self.screen == Screen::Register
                    && self.focus.is_focused(window)
                    && !self.pos.read(cx).local.cart.is_empty() =>
            {
                navigate("/pos/payment", cx)
            }
            _ => {}
        }
    }

    fn gate_view(&mut self, kind: GateKind, window: &mut Window, cx: &mut Context<Self>) -> AnyView {
        if let Some((k, v)) = &self.gate_view {
            if *k == kind {
                return v.clone();
            }
        }
        let view = match kind {
            GateKind::Location => gate::location_select(window, cx),
            GateKind::Pin => gate::pin_login(window, cx),
            GateKind::Register => gate::open_register(window, cx),
        };
        self.gate_view = Some((kind, view.clone()));
        view
    }

    fn render_top_bar(&self, gated: bool, cx: &mut Context<Self>) -> impl IntoElement {
        let p = self.pos.read(cx);
        let terminal =
            p.terminal().map(|t| format!("{} · {}", kit::or_dash(&t.location_name), kit::or_dash(&t.terminal_name)));
        let queued = p.queued_count();
        let online = p.online;
        let employee = p.employee.as_ref().map(|e| format!("{} · {}", e.name, role_label(&e.role)));
        let business = p.business_name.clone();
        h_flex()
            .flex_row_dir(cx)
            .w_full()
            .h(px(56.))
            .flex_shrink_0()
            .px_4()
            .gap_3()
            .items_center()
            .border_b_1()
            .border_color(cx.theme().border)
            .bg(cx.theme().secondary)
            .child(div().text_lg().font_bold().child("RTYLR POS"))
            .child(
                v_flex()
                    .min_w_0()
                    .child(div().text_sm().font_medium().truncate().child(business))
                    .when_some(terminal, |d, t| d.child(div().text_xs().text_color(cx.theme().muted_foreground).truncate().child(t))),
            )
            .child(kit::spacer())
            .child(widgets::status_tag(
                if online { t("desktopPos.top.online") } else { t("desktopPos.top.offline") },
                if online { Tone::Success } else { Tone::Warning },
            ))
            .when(queued > 0, |d| {
                d.child(
                    Button::new("queued")
                        .warning()
                        .small()
                        .icon(IconName::CloudOff)
                        .label(t_count("desktopPos.top.queued", queued as i64))
                        .on_click(|_, _, cx| navigate("/pos/offline", cx)),
                )
            })
            .when(!gated, |d| {
                d.when_some(employee, |d, e| d.child(div().text_sm().font_medium().child(e)))
                    .child(
                        Button::new("help")
                            .ghost()
                            .icon(IconName::CircleQuestionMark)
                            .tooltip(t("desktopPos.help.title"))
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.pos.update(cx, |p, cx| {
                                    p.help_open = !p.help_open;
                                    cx.notify();
                                })
                            })),
                    )
                    .child(
                        Button::new("palette")
                            .ghost()
                            .icon(IconName::Command)
                            .tooltip(t("desktopPos.palette.title"))
                            .on_click(cx.listener(|this, _, window, cx| {
                                this.pos.update(cx, |p, cx| {
                                    p.palette_open = true;
                                    cx.notify();
                                });
                                kit::set_text(&this.palette, "", window, cx);
                                this.palette.update(cx, |s, cx| s.focus(window, cx));
                            })),
                    )
                    .child(
                        Button::new("lock")
                            .outline()
                            .icon(IconName::Lock)
                            .label(t("desktopPos.top.switchOperator"))
                            .on_click(cx.listener(|this, _, _, cx| this.pos.update(cx, |p, cx| p.sign_out(cx)))),
                    )
            })
            .child(
                Button::new("exit-portal")
                    .outline()
                    .icon(IconName::LogOut)
                    .label(t("desktopPos.top.exit"))
                    .on_click(|_, _, cx| navigate("/", cx)),
            )
    }

    fn render_rail(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let p = self.pos.read(cx);
        let entries: Vec<NavEntry> = nav().into_iter().filter(|e| p.feature(e.screen.feature())).collect();
        let current = self.screen;
        v_flex()
            .id("pos-rail")
            .w(px(92.))
            .h_full()
            .flex_shrink_0()
            .overflow_y_scroll()
            .py_2()
            .gap_1()
            .border_e(px(1.), cx)
            .border_color(cx.theme().border)
            .children(entries.into_iter().map(|e| {
                let active = e.screen == current
                    || (current == Screen::Payment && e.screen == Screen::Register)
                    || (current == Screen::Receipt && e.screen == Screen::Receipts);
                let path = e.path;
                v_flex()
                    .id(SharedString::from(format!("rail-{path}")))
                    .mx_1()
                    .py_2()
                    .gap_1()
                    .items_center()
                    .rounded_md()
                    .cursor_pointer()
                    .when(active, |d| d.bg(cx.theme().accent).text_color(cx.theme().accent_foreground))
                    .hover(|s| s.bg(cx.theme().accent))
                    .child(Icon::new(e.icon).size_5())
                    .child(div().text_xs().text_center().line_clamp(2).child(t(e.label)))
                    .on_click(move |_, _, cx| navigate(path, cx))
            }))
    }

    fn render_help(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let rows = [
            ("Ctrl+K", "desktopPos.help.palette"),
            ("F1", "desktopPos.help.help"),
            ("F2", "desktopPos.help.discount"),
            ("F3", "desktopPos.help.refund"),
            ("Enter", "desktopPos.help.charge"),
            ("Esc", "desktopPos.help.close"),
        ];
        overlay(
            "help",
            widgets::card(cx)
                .w(px(420.))
                .child(kit::title(t("desktopPos.help.title"), cx))
                .children(rows.iter().map(|(k, label)| {
                    kit::row(cx)
                        .justify_between()
                        .child(div().child(t(label)))
                        .child(div().px_2().py_1().rounded_md().bg(cx.theme().muted).font_family("monospace").child(*k))
                }))
                .child(
                    Button::new("help-close")
                        .outline()
                        .label(t("common.close"))
                        .on_click(cx.listener(|this, _, w, cx| this.close_overlays(w, cx))),
                ),
            cx,
        )
    }

    fn render_palette(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let cmds = self.commands(cx);
        overlay(
            "palette",
            widgets::card(cx)
                .w(px(480.))
                .child(Input::new(&self.palette).large())
                .child(
                    v_flex().id("palette-list").max_h(px(380.)).overflow_y_scroll().gap_1().children(cmds.into_iter().map(|c| {
                        let path = c.path;
                        h_flex()
                            .flex_row_dir(cx)
                            .id(SharedString::from(format!("cmd-{path}")))
                            .gap_2()
                            .p_2()
                            .rounded_md()
                            .cursor_pointer()
                            .hover(|s| s.bg(cx.theme().accent))
                            .child(Icon::new(c.icon).size_4())
                            .child(t(c.label))
                            .on_click(cx.listener(move |this, _, w, cx| {
                                this.close_overlays(w, cx);
                                navigate(path, cx);
                            }))
                    })),
                ),
            cx,
        )
    }

    fn render_body(&mut self, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let gate = self.pos.read(cx).gate(self.screen.needs_session());
        match gate {
            Some(Gate::Location) => self.gate_view(GateKind::Location, window, cx).into_any_element(),
            Some(Gate::Pin) => self.gate_view(GateKind::Pin, window, cx).into_any_element(),
            Some(Gate::OpenRegister) => self.gate_view(GateKind::Register, window, cx).into_any_element(),
            Some(Gate::Loading) | Some(Gate::CheckingRegister) => {
                v_flex().size_full().justify_center().child(widgets::loading_state(cx)).into_any_element()
            }
            Some(Gate::Settings(e)) => v_flex()
                .size_full()
                .justify_center()
                .child(widgets::muted(t("desktopPos.gate.settingsFailed"), cx).text_center())
                .child(widgets::error_state(
                    &e,
                    cx.listener(|this, _, _, cx| this.pos.update(cx, |p, cx| p.load_server_settings(cx))),
                    cx,
                ))
                .into_any_element(),
            None => {
                if !self.pos.read(cx).feature(self.screen.feature()) {
                    return v_flex()
                        .size_full()
                        .justify_center()
                        .child(widgets::empty_state(
                            IconName::Ban,
                            t("desktopPos.feature.offTitle"),
                            Some(t("desktopPos.feature.offBody").into()),
                            Some(kit::back_button("feature-back", "/pos").into_any_element()),
                            cx,
                        ))
                        .into_any_element();
                }
                let content = match &self.content {
                    Some(c) => c.clone(),
                    None => {
                        let c = (self.build)(&self.route, window, cx);
                        self.content = Some(c.clone());
                        c
                    }
                };
                content.into_any_element()
            }
        }
    }
}

pub fn role_label(role: &str) -> String {
    let key = format!("desktopPos.roles.{role}");
    if rtylr_core::i18n::has_key(&key) {
        t(&key)
    } else {
        kit::or_dash(role)
    }
}

fn overlay(id: &'static str, content: impl IntoElement, cx: &App) -> Stateful<Div> {
    div()
        .id(id)
        .absolute()
        .inset_0()
        .flex()
        .items_start()
        .justify_center()
        .pt(px(96.))
        .bg(cx.theme().overlay)
        .child(content)
}

impl Render for PosPage {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let gated = self.pos.read(cx).gate(self.screen.needs_session()).is_some();
        let show_rail = !gated && self.pos.read(cx).config.quick_access_sidebar;
        let (help, palette) = {
            let p = self.pos.read(cx);
            (p.help_open && !gated, p.palette_open && !gated)
        };
        let offline_register = matches!(self.pos.read(cx).register, Register::Unreachable) && !gated;
        let body = self.render_body(window, cx);
        v_flex()
            .id("pos-root")
            .track_focus(&self.focus)
            .key_context("PosRegister")
            .size_full()
            .relative()
            .bg(cx.theme().background)
            .on_key_down(cx.listener(Self::on_key))
            .capture_any_mouse_down(cx.listener(|this, _, _, cx| this.pos.update(cx, |p, _| p.touch())))
            .capture_key_down(cx.listener(|this, _, _, cx| this.pos.update(cx, |p, _| p.touch())))
            .child(self.render_top_bar(gated, cx))
            .when(offline_register, |d| {
                d.child(
                    div()
                        .w_full()
                        .px_4()
                        .py_1()
                        .bg(cx.theme().warning)
                        .text_color(cx.theme().warning_foreground)
                        .text_sm()
                        .child(t("desktopPos.top.registerUnverified")),
                )
            })
            .child(
                h_flex()
                    .flex_row_dir(cx)
                    .flex_1()
                    .min_h_0()
                    .w_full()
                    .when(show_rail, |d| d.child(self.render_rail(cx)))
                    .child(div().flex_1().min_w_0().h_full().child(body)),
            )
            .when(help, |d| d.child(self.render_help(cx)))
            .when(palette, |d| d.child(self.render_palette(cx)))
    }
}
