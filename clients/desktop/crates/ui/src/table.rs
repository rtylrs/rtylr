//! A list table over owned rows with declarative columns, for the common
//! "list of records" screen. Use `gpui_kit::component::table` directly for
//! editable or grouped tables.

use gpui_kit::component::{
    table::{Column, ColumnSort, DataTable, TableDelegate, TableEvent, TableState},
    ActiveTheme as _,
};
use gpui_kit::*;
use std::rc::Rc;

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Align {
    Start,
    End,
}

type CellText<R> = Rc<dyn Fn(&R) -> SharedString>;
type CellView<R> = Rc<dyn Fn(&R, &mut Window, &mut App) -> AnyElement>;
type SortKey<R> = Rc<dyn Fn(&R, &R) -> std::cmp::Ordering>;

pub struct ColumnDef<R> {
    key: SharedString,
    label: SharedString,
    width: Pixels,
    align: Align,
    text: CellText<R>,
    view: Option<CellView<R>>,
    sort: Option<SortKey<R>>,
}

impl<R: 'static> ColumnDef<R> {
    pub fn new(
        key: impl Into<SharedString>,
        label: impl Into<SharedString>,
        text: impl Fn(&R) -> SharedString + 'static,
    ) -> Self {
        Self {
            key: key.into(),
            label: label.into(),
            width: px(160.),
            align: Align::Start,
            text: Rc::new(text),
            view: None,
            sort: None,
        }
    }

    pub fn width(mut self, w: f32) -> Self {
        self.width = px(w);
        self
    }

    /// Numbers and money align to the end edge.
    pub fn end(mut self) -> Self {
        self.align = Align::End;
        self
    }

    /// Custom cell content (tags, buttons); `text` is still used for
    /// accessibility and copying.
    pub fn view(mut self, f: impl Fn(&R, &mut Window, &mut App) -> AnyElement + 'static) -> Self {
        self.view = Some(Rc::new(f));
        self
    }

    pub fn sortable(mut self, f: impl Fn(&R, &R) -> std::cmp::Ordering + 'static) -> Self {
        self.sort = Some(Rc::new(f));
        self
    }
}

pub struct RecordTable<R> {
    columns: Vec<ColumnDef<R>>,
    rows: Vec<R>,
    empty: SharedString,
}

impl<R: 'static> RecordTable<R> {
    pub fn rows(&self) -> &[R] {
        &self.rows
    }

    pub fn row(&self, ix: usize) -> Option<&R> {
        self.rows.get(ix)
    }

    pub fn set_rows(&mut self, rows: Vec<R>) {
        self.rows = rows;
    }
}

impl<R: 'static> TableDelegate for RecordTable<R> {
    fn columns_count(&self, _: &App) -> usize {
        self.columns.len()
    }

    fn rows_count(&self, _: &App) -> usize {
        self.rows.len()
    }

    fn column(&self, col: usize, _: &App) -> Column {
        let c = &self.columns[col];
        let mut column = Column::new(c.key.clone(), c.label.clone()).width(c.width);
        if c.align == Align::End {
            column = column.text_right();
        }
        if c.sort.is_some() {
            column = column.sortable();
        }
        column
    }

    fn cell_label(&self, row: usize, col: usize, _: &App) -> Option<SharedString> {
        let r = self.rows.get(row)?;
        Some((self.columns.get(col)?.text)(r))
    }

    fn render_td(
        &mut self,
        row: usize,
        col: usize,
        window: &mut Window,
        cx: &mut Context<TableState<Self>>,
    ) -> impl IntoElement {
        let (Some(r), Some(c)) = (self.rows.get(row), self.columns.get(col)) else {
            return div().into_any_element();
        };
        match &c.view {
            Some(view) => view(r, window, cx),
            None => div().truncate().child((c.text)(r)).into_any_element(),
        }
    }

    fn perform_sort(
        &mut self,
        col: usize,
        sort: ColumnSort,
        _: &mut Window,
        _: &mut Context<TableState<Self>>,
    ) {
        let Some(key) = self.columns.get(col).and_then(|c| c.sort.clone()) else {
            return;
        };
        match sort {
            ColumnSort::Ascending => self.rows.sort_by(|a, b| key(a, b)),
            ColumnSort::Descending => self.rows.sort_by(|a, b| key(b, a)),
            ColumnSort::Default => {}
        }
    }

    fn render_empty(
        &mut self,
        _: &mut Window,
        cx: &mut Context<TableState<Self>>,
    ) -> impl IntoElement {
        div()
            .size_full()
            .flex()
            .items_center()
            .justify_center()
            .text_color(cx.theme().muted_foreground)
            .child(self.empty.clone())
    }
}

/// Builds a table entity; subscribe to it for row clicks.
pub fn record_table<R: 'static, V: 'static>(
    columns: Vec<ColumnDef<R>>,
    rows: Vec<R>,
    empty: impl Into<SharedString>,
    window: &mut Window,
    cx: &mut Context<V>,
) -> Entity<TableState<RecordTable<R>>> {
    let delegate = RecordTable {
        columns,
        rows,
        empty: empty.into(),
    };
    cx.new(|cx| TableState::new(delegate, window, cx))
}

/// Replaces a table's rows and redraws it.
pub fn set_rows<R: 'static>(
    table: &Entity<TableState<RecordTable<R>>>,
    rows: Vec<R>,
    cx: &mut App,
) {
    table.update(cx, |t, cx| {
        t.delegate_mut().set_rows(rows);
        t.refresh(cx);
        cx.notify();
    });
}

/// Calls `f` with the clicked or Enter-activated row.
pub fn on_row_activate<R: Clone + 'static, V: 'static>(
    table: &Entity<TableState<RecordTable<R>>>,
    window: &mut Window,
    cx: &mut Context<V>,
    f: impl Fn(&mut V, R, &mut Window, &mut Context<V>) + 'static,
) -> Subscription {
    cx.subscribe_in(
        table,
        window,
        move |view, table, event: &TableEvent, window, cx| {
            let row = match event {
                TableEvent::SelectRow(ix) | TableEvent::DoubleClickedRow(ix) => Some(*ix),
                _ => None,
            };
            if let Some(r) = row.and_then(|ix| table.read(cx).delegate().row(ix).cloned()) {
                f(view, r, window, cx);
            }
        },
    )
}

pub fn table_view<R: 'static>(
    table: &Entity<TableState<RecordTable<R>>>,
) -> DataTable<RecordTable<R>> {
    DataTable::new(table).stripe(true)
}
