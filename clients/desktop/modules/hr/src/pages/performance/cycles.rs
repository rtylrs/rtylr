//! `/hr/performance`, cycle detail, `/hr/performance/my-review` and goals.
use rtylr_ui::prelude::*;

pub struct Cycles;
impl Cycles {
    pub fn new(_: &mut Window, _: &mut Context<Self>) -> Self {
        Self
    }
}
impl Render for Cycles {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        div()
    }
}
pub struct CycleDetail;
impl CycleDetail {
    pub fn new(_: i64, _: &mut Window, _: &mut Context<Self>) -> Self {
        Self
    }
}
impl Render for CycleDetail {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        div()
    }
}
pub struct MyReview;
impl MyReview {
    pub fn new(_: &mut Window, _: &mut Context<Self>) -> Self {
        Self
    }
}
impl Render for MyReview {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        div()
    }
}
pub struct Goals;
impl Goals {
    pub fn new(_: &mut Window, _: &mut Context<Self>) -> Self {
        Self
    }
}
impl Render for Goals {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        div()
    }
}
