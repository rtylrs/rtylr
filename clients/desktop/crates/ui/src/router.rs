//! Path-based navigation mirroring the web Portal's routes, so a path like
//! `/erp/products/42` means the same screen on both.

use gpui_kit::{App, AppContext as _, Context, Entity, EventEmitter, Global};
use std::collections::HashMap;

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct RouteMatch {
    pub path: String,
    pub params: HashMap<String, String>,
    pub query: HashMap<String, String>,
}

impl RouteMatch {
    pub fn param(&self, name: &str) -> Option<&str> {
        self.params.get(name).map(String::as_str)
    }

    /// A numeric `:id`-style parameter.
    pub fn id(&self, name: &str) -> Option<i64> {
        self.param(name).and_then(|v| v.parse().ok())
    }

    pub fn query(&self, name: &str) -> Option<&str> {
        self.query.get(name).map(String::as_str)
    }
}

fn split_path(path: &str) -> (&str, HashMap<String, String>) {
    let (path, query) = path.split_once('?').unwrap_or((path, ""));
    let query = query
        .split('&')
        .filter(|kv| !kv.is_empty())
        .map(|kv| {
            let (k, v) = kv.split_once('=').unwrap_or((kv, ""));
            (k.to_string(), v.to_string())
        })
        .collect();
    (path, query)
}

/// Matches `/erp/products/:id`, with `*` matching the rest of the path.
pub fn match_pattern(pattern: &str, path: &str) -> Option<RouteMatch> {
    let (bare, query) = split_path(path);
    let pat: Vec<&str> = pattern
        .trim_matches('/')
        .split('/')
        .filter(|s| !s.is_empty())
        .collect();
    let got: Vec<&str> = bare
        .trim_matches('/')
        .split('/')
        .filter(|s| !s.is_empty())
        .collect();
    let mut params = HashMap::new();
    for (i, seg) in pat.iter().enumerate() {
        if *seg == "*" {
            params.insert("*".to_string(), got.get(i..).unwrap_or_default().join("/"));
            return Some(RouteMatch {
                path: path.to_string(),
                params,
                query,
            });
        }
        let value = got.get(i)?;
        if let Some(name) = seg.strip_prefix(':') {
            params.insert(name.to_string(), (*value).to_string());
        } else if seg != value {
            return None;
        }
    }
    (pat.len() == got.len()).then(|| RouteMatch {
        path: path.to_string(),
        params,
        query,
    })
}

pub struct Navigator {
    current: String,
    back: Vec<String>,
    forward: Vec<String>,
}

#[derive(Debug, Clone)]
pub struct Navigated(pub String);

impl EventEmitter<Navigated> for Navigator {}

impl Navigator {
    pub fn current(&self) -> &str {
        &self.current
    }

    pub fn can_go_back(&self) -> bool {
        !self.back.is_empty()
    }

    pub fn can_go_forward(&self) -> bool {
        !self.forward.is_empty()
    }

    fn go(&mut self, path: String, cx: &mut Context<Self>) {
        cx.emit(Navigated(path.clone()));
        self.current = path;
        cx.notify();
    }
}

struct GlobalNavigator(Entity<Navigator>);
impl Global for GlobalNavigator {}

pub fn init(start: &str, cx: &mut App) -> Entity<Navigator> {
    let nav = cx.new(|_| Navigator {
        current: start.to_string(),
        back: vec![],
        forward: vec![],
    });
    cx.set_global(GlobalNavigator(nav.clone()));
    nav
}

pub fn navigator(cx: &App) -> Entity<Navigator> {
    cx.global::<GlobalNavigator>().0.clone()
}

pub fn current_path(cx: &App) -> String {
    navigator(cx).read(cx).current.clone()
}

/// Navigates to `path` from anywhere: views, listeners or async callbacks.
pub fn navigate(path: impl Into<String>, cx: &mut App) {
    let path = path.into();
    navigator(cx).update(cx, |nav, cx| {
        if nav.current == path {
            return;
        }
        let prev = std::mem::take(&mut nav.current);
        nav.back.push(prev);
        nav.forward.clear();
        nav.go(path, cx);
    });
}

/// Replaces the current entry, e.g. after creating a record.
pub fn replace(path: impl Into<String>, cx: &mut App) {
    let path = path.into();
    navigator(cx).update(cx, |nav, cx| nav.go(path, cx));
}

pub fn back(cx: &mut App) {
    navigator(cx).update(cx, |nav, cx| {
        if let Some(prev) = nav.back.pop() {
            let cur = std::mem::take(&mut nav.current);
            nav.forward.push(cur);
            nav.go(prev, cx);
        }
    });
}

pub fn forward(cx: &mut App) {
    navigator(cx).update(cx, |nav, cx| {
        if let Some(next) = nav.forward.pop() {
            let cur = std::mem::take(&mut nav.current);
            nav.back.push(cur);
            nav.go(next, cx);
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn matches_params_wildcards_and_query() {
        let m = match_pattern("/erp/products/:id", "/erp/products/42?tab=stock").unwrap();
        assert_eq!(m.id("id"), Some(42));
        assert_eq!(m.query("tab"), Some("stock"));
        assert!(match_pattern("/erp/products/:id", "/erp/products").is_none());
        assert!(match_pattern("/erp/products", "/erp/products/42").is_none());
        let w = match_pattern("/pos/*", "/pos/orders/7").unwrap();
        assert_eq!(w.param("*"), Some("orders/7"));
        assert!(match_pattern("/", "/").is_some());
    }
}
