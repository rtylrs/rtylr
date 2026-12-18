use rtylr_ui::prelude::*;

pub struct Timesheets;
impl Timesheets {
    pub fn new(_: &mut Window, _: &mut Context<Self>) -> Self {
        Self
    }
}
impl Render for Timesheets {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        div()
    }
}
pub struct Approvals;
impl Approvals {
    pub fn new(_: &mut Window, _: &mut Context<Self>) -> Self {
        Self
    }
}
impl Render for Approvals {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        div()
    }
}
pub struct TimesheetDetail;
impl TimesheetDetail {
    pub fn new(_: i64, _: &mut Window, _: &mut Context<Self>) -> Self {
        Self
    }
}
impl Render for TimesheetDetail {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        div()
    }
}
