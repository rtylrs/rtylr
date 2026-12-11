//! HR dashboard, reports, general HR settings and the setup wizard.

mod dashboard;
mod reports;
mod settings;
mod setup;

use crate::config::gated;
use rtylr_ui::prelude::*;

pub fn dashboard(m: &RouteMatch, window: &mut Window, cx: &mut App) -> AnyView {
    gated(m, window, cx, |_, window, cx| {
        cx.new(|cx| dashboard::Dashboard::new(window, cx)).into()
    })
}

pub fn reports(m: &RouteMatch, window: &mut Window, cx: &mut App) -> AnyView {
    gated(m, window, cx, |_, window, cx| {
        cx.new(|cx| reports::Reports::new(window, cx)).into()
    })
}

pub fn settings(m: &RouteMatch, window: &mut Window, cx: &mut App) -> AnyView {
    gated(m, window, cx, |_, window, cx| {
        cx.new(|cx| settings::Settings::new(window, cx)).into()
    })
}

/// The wizard runs before setup is complete, so it is not config-gated.
pub fn setup(_: &RouteMatch, window: &mut Window, cx: &mut App) -> AnyView {
    cx.new(|cx| setup::SetupWizard::new(window, cx)).into()
}

// The option lists are the web's own `@voxire/config` sources, read at build
// time so the two apps never drift.
// The setup wizard's company step (not ported yet) picks a timezone from this.
#[cfg_attr(not(test), allow(dead_code))]
const TIMEZONES_TS: &str = include_str!("../../../../../../packages/config/src/timezones.ts");
const INDUSTRIES_TS: &str = include_str!("../../../../../../packages/config/src/industries.ts");

/// `{ value: 'x', label: "y" }` entries of a TS option array.
pub(crate) fn parse_options(src: &str) -> Vec<(String, String)> {
    fn quoted(s: &str) -> Option<(String, &str)> {
        let s = s.trim_start();
        let q = s.chars().next().filter(|c| *c == '\'' || *c == '"')?;
        let rest = &s[1..];
        let end = rest.find(q)?;
        Some((rest[..end].to_string(), &rest[end + 1..]))
    }
    src.lines()
        .filter_map(|line| {
            let after = line.split_once("value:")?.1;
            let (value, rest) = quoted(after)?;
            let (label, _) = quoted(rest.split_once("label:")?.1)?;
            Some((value, label))
        })
        .collect()
}

#[cfg_attr(not(test), allow(dead_code))]
pub(crate) fn timezones() -> Vec<(String, String)> {
    parse_options(TIMEZONES_TS)
}

pub(crate) fn industries() -> Vec<(String, String)> {
    parse_options(INDUSTRIES_TS)
}

#[cfg(test)]
mod tests {
    use super::{industries, parse_options, timezones};

    #[test]
    fn reads_both_quote_styles() {
        let src = "  { value: 'A/B', label: 'UTC - B' },\n  { value: 'C', label: \"St. John's\" },\n  value: string;";
        assert_eq!(
            parse_options(src),
            vec![
                ("A/B".to_string(), "UTC - B".to_string()),
                ("C".to_string(), "St. John's".to_string())
            ]
        );
    }

    #[test]
    fn shared_option_lists_are_present() {
        let tz = timezones();
        assert!(tz.len() > 300);
        assert!(tz.iter().any(|(v, _)| v == "America/St_Johns"));
        assert!(industries().iter().any(|(v, _)| v == "restaurant"));
    }
}
