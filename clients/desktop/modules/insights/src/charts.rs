//! Chart wrappers over gpui-component's charts. Values are plotted exactly as
//! the server returned them; only labels and tooltips are formatted.

use gpui_kit::component::chart::{AreaChart, BarChart};
use rtylr_ui::prelude::*;
use std::rc::Rc;

#[derive(Clone, Debug, PartialEq)]
pub struct Point {
    pub label: SharedString,
    pub value: f64,
}

impl Point {
    pub fn new(label: impl Into<SharedString>, value: f64) -> Self {
        Self {
            label: label.into(),
            value,
        }
    }
}

type Fmt = Rc<dyn Fn(f64) -> String>;

/// A filled trend line with a formatted value axis.
pub fn area(
    id: &'static str,
    points: Vec<Point>,
    height: f32,
    a11y: String,
    fmt: impl Fn(f64) -> String + 'static,
    cx: &App,
) -> impl IntoElement {
    let fmt: Fmt = Rc::new(fmt);
    let tick = fmt.clone();
    let color = cx.theme().primary;
    div().w_full().h(px(height)).child(
        AreaChart::new(points)
            .id(id)
            .accessibility_label(a11y)
            .x(|p: &Point| p.label.clone())
            .y(|p: &Point| p.value)
            .stroke(color)
            .fill(color.opacity(0.12))
            .tick_margin(6)
            .y_axis(true)
            .y_tick_format(move |v| tick(v))
            .tooltip_value(move |_, _, v| fmt(v).into()),
    )
}

/// Vertical bars, or horizontal ones for long category names.
pub fn bars(
    id: &'static str,
    points: Vec<Point>,
    height: f32,
    horizontal: bool,
    a11y: String,
    fmt: impl Fn(f64) -> String + 'static,
    cx: &App,
) -> impl IntoElement {
    let fmt: Fmt = Rc::new(fmt);
    let tick = fmt.clone();
    let color = cx.theme().primary;
    let mut chart = BarChart::new(points)
        .id(id)
        .accessibility_label(a11y)
        .band(|p: &Point| p.label.clone())
        .value(|p: &Point| p.value)
        .fill(move |_, _, _, _| color.opacity(0.75))
        .value_axis(true)
        .value_tick_format(move |v| tick(v))
        .tooltip_value(move |_, v| fmt(v).into());
    if horizontal {
        chart = chart.alignment(gpui_kit::base::plot::shape::BarAlignment::Left);
    }
    div().w_full().h(px(height)).child(chart)
}

/// A small decorative bar sparkline; the figure is already in text beside it.
pub fn sparkline(points: Vec<Point>, cx: &App) -> impl IntoElement {
    let color = cx.theme().primary;
    div().w_full().h(px(44.)).child(
        BarChart::new(points)
            .id("revenue-sparkline")
            .band(|p: &Point| p.label.clone())
            .value(|p: &Point| p.value)
            .fill(move |_, _, _, _| color.opacity(0.6))
            .label_axis(false)
            .grid(false)
            .interactive(false),
    )
}
