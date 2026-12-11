//! The board's pure rules, ported from the web's `orderSteps.ts`,
//! `phoneReach.ts`, `ticketPoller.ts`, `ticketNumber.ts` and `claimPager.ts`.

use rtylr_api::contracts::pager::v1::Ticket;

pub const POLL_INTERVAL_MS: u64 = 3_000;
const PAGE_OPEN_WINDOW_MS: i64 = 45_000;
const UNANSWERED_AFTER_MS: i64 = 60_000;

fn days_from_civil(y: i64, m: i64, d: i64) -> i64 {
    let y = if m <= 2 { y - 1 } else { y };
    let era = if y >= 0 { y } else { y - 399 } / 400;
    let yoe = y - era * 400;
    let doy = (153 * (if m > 2 { m - 3 } else { m + 9 }) + 2) / 5 + d - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    era * 146097 + doe - 719468
}

/// Milliseconds since the epoch for an RFC 3339 timestamp, the way
/// `Date.parse` reads the server's times; `None` for anything else.
pub fn parse_ms(raw: &str) -> Option<i64> {
    let s = raw.trim();
    let num = |a: usize, b: usize| s.get(a..b).filter(|p| p.bytes().all(|c| c.is_ascii_digit()))?.parse::<i64>().ok();
    if s.len() < 19 || !matches!(s.as_bytes()[10], b'T' | b't' | b' ') {
        return None;
    }
    let (y, mo, d, h, mi, se) = (num(0, 4)?, num(5, 7)?, num(8, 10)?, num(11, 13)?, num(14, 16)?, num(17, 19)?);
    if !(1..=12).contains(&mo) || !(1..=31).contains(&d) || h > 23 || mi > 59 || se > 60 {
        return None;
    }
    let mut rest = &s[19..];
    let mut ms = 0;
    if let Some(frac) = rest.strip_prefix('.') {
        let digits = frac.bytes().take_while(u8::is_ascii_digit).count();
        if digits == 0 {
            return None;
        }
        let padded = format!("{:0<3}", &frac[..digits.min(3)]);
        ms = padded.parse::<i64>().ok()?;
        rest = &frac[digits..];
    }
    let offset_min = match rest {
        "Z" | "z" => 0,
        r if r.len() == 6 && (r.starts_with('+') || r.starts_with('-')) && &r[3..4] == ":" => {
            let oh: i64 = r[1..3].parse().ok()?;
            let om: i64 = r[4..6].parse().ok()?;
            let sign = if r.starts_with('-') { -1 } else { 1 };
            sign * (oh * 60 + om)
        }
        _ => return None,
    };
    let secs = days_from_civil(y, mo, d) * 86_400 + h * 3600 + mi * 60 + se - offset_min * 60;
    Some(secs * 1000 + ms)
}

fn since_ms(at: &str, server_time: &str) -> Option<i64> {
    Some(parse_ms(server_time)? - parse_ms(at)?)
}

/// True when `incoming` was built before the answer on screen: a slow poll
/// must not put a ready order back to waiting.
pub fn is_stale_answer(shown: &str, incoming: &str) -> bool {
    match (parse_ms(shown), parse_ms(incoming)) {
        (Some(a), Some(b)) => b < a,
        _ => false,
    }
}

/// Whole minutes between creation and the board's last answer.
pub fn minutes_since(created_at: &str, server_time: &str) -> i64 {
    since_ms(created_at, server_time).map(|ms| (ms / 60_000).max(0)).unwrap_or(0)
}

/// Minutes left until a time, rounded up; `None` without one.
pub fn minutes_until(at: &str, server_time: &str) -> Option<i64> {
    let left = parse_ms(at)? - parse_ms(server_time)?;
    Some(((left as f64) / 60_000.0).ceil().max(0.0) as i64)
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Stage {
    Pending,
    Confirmed,
    Preparing,
    Ready,
}

impl Stage {
    pub fn key(self) -> &'static str {
        match self {
            Stage::Pending => "pending",
            Stage::Confirmed => "confirmed",
            Stage::Preparing => "preparing",
            Stage::Ready => "ready",
        }
    }

    /// The step the order card's main button moves it to.
    pub fn next(self) -> &'static str {
        match self {
            Stage::Pending => "confirmed",
            Stage::Confirmed => "preparing",
            Stage::Preparing => "ready",
            Stage::Ready => "served",
        }
    }

    /// A ready order is handed over or not; anything before can be called off.
    pub fn can_cancel(self) -> bool {
        self != Stage::Ready
    }
}

/// The step a ticket's order is at; `None` for a walk-in phone.
pub fn order_stage(t: &Ticket) -> Option<Stage> {
    t.order_id.filter(|id| id.0 != 0)?;
    Some(match t.order_status.as_str() {
        "pending" => Stage::Pending,
        "confirmed" => Stage::Confirmed,
        "preparing" => Stage::Preparing,
        "ready" => Stage::Ready,
        _ if t.status == "ready" => Stage::Ready,
        _ => Stage::Confirmed,
    })
}

pub fn order_source(t: &Ticket) -> Option<&'static str> {
    match t.source.as_str() {
        "menu" => Some("menu"),
        "counter" => Some("counter"),
        _ => None,
    }
}

/// A new estimate only counts once the order is taken on.
pub fn can_set_eta(stage: Option<Stage>) -> bool {
    !matches!(stage, Some(Stage::Pending) | Some(Stage::Ready))
}

pub const ETA_MIN: i64 = 1;
pub const ETA_MAX: i64 = 120;
pub const ETA_STEPS: [i64; 3] = [-5, 5, 15];

/// Minutes from now an ETA step asks for, within what the server takes;
/// `None` when it would change nothing.
pub fn shifted_eta(left: Option<i64>, step: i64) -> Option<i64> {
    if left.is_none() && step < 0 {
        return None;
    }
    let next = (left.unwrap_or(0) + step).clamp(ETA_MIN, ETA_MAX);
    (Some(next) != left).then_some(next)
}

pub const MENU_ORDER_TYPES: [&str; 3] = ["self_service", "pickup", "dine_in"];

/// The comma list UpdateSettings takes after one box changes; "" is none.
pub fn menu_order_types_patch(current: &[String], kind: &str, on: bool) -> String {
    MENU_ORDER_TYPES
        .iter()
        .filter(|c| if **c == kind { on } else { current.iter().any(|x| x == *c) })
        .copied()
        .collect::<Vec<_>>()
        .join(",")
}

/// Kitchen capacity choices, orders per 15 minutes, plus a saved odd value.
pub fn capacity_choices(saved: i32) -> Vec<i32> {
    let mut v = vec![0, 2, 3, 4, 5, 6, 8, 10, 12, 15, 20, 25, 30, 40, 50, saved];
    v.sort_unstable();
    v.dedup();
    v
}

pub const PREP_OPTIONS: [i32; 8] = [0, 3, 5, 8, 10, 15, 20, 30];
const QUICK_PREP: [i32; 6] = [0, 5, 10, 15, 20, 30];

/// The dock's ready-in choices: the quick ones plus the venue's usual time.
pub fn quick_prep_choices(usual: i32) -> Vec<i32> {
    let mut v: Vec<i32> = QUICK_PREP.iter().copied().chain([usual]).collect();
    v.sort_unstable();
    v.dedup();
    v
}

pub const BUSY_EXTRA: [i32; 3] = [10, 15, 20];
pub const BUSY_FOR: [i32; 3] = [15, 30, 60];
pub const LABEL_MODES: [&str; 3] = ["either", "number", "name"];
pub const RINGTONES: [&str; 5] = ["bell", "chime", "marimba", "ring", "beep"];

pub fn label_mode(raw: &str) -> &'static str {
    LABEL_MODES.iter().find(|m| **m == raw).copied().unwrap_or("either")
}

pub fn ringtone(raw: &str) -> &'static str {
    RINGTONES.iter().find(|m| **m == raw).copied().unwrap_or("bell")
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Reach {
    Page,
    Push,
    None,
}

impl Reach {
    pub fn key(self) -> &'static str {
        match self {
            Reach::Page => "page",
            Reach::Push => "push",
            Reach::None => "none",
        }
    }
}

/// How the customer's phone will hear about the order.
pub fn phone_reach(t: &Ticket, server_time: &str) -> Reach {
    if since_ms(&t.phone_seen_at, server_time).is_some_and(|ago| ago <= PAGE_OPEN_WINDOW_MS) {
        Reach::Page
    } else if t.push_on {
        Reach::Push
    } else {
        Reach::None
    }
}

/// A ready order whose last ring has gone unanswered too long.
pub fn not_answering(t: &Ticket, server_time: &str) -> bool {
    if t.status != "ready" || !t.acknowledged_at.is_empty() {
        return false;
    }
    let rang = if t.reminded_at.is_empty() { &t.ready_at } else { &t.reminded_at };
    since_ms(rang, server_time).is_some_and(|ago| ago >= UNANSWERED_AFTER_MS)
}

/// The board's three queues: unlabelled phones, waiting orders (pending ones
/// first) and ready orders.
pub fn lanes(tickets: &[Ticket]) -> (Vec<Ticket>, Vec<Ticket>, Vec<Ticket>) {
    let new = tickets.iter().filter(|t| t.status == "waiting" && t.label_kind.is_empty()).cloned().collect();
    let waiting: Vec<Ticket> =
        tickets.iter().filter(|t| t.status == "waiting" && !t.label_kind.is_empty()).cloned().collect();
    let (pending, rest): (Vec<Ticket>, Vec<Ticket>) =
        waiting.into_iter().partition(|t| order_stage(t) == Some(Stage::Pending));
    let ready = tickets.iter().filter(|t| t.status == "ready").cloned().collect();
    (new, pending.into_iter().chain(rest).collect(), ready)
}

/// ASCII digits and capitals, at most twelve; Arabic-Indic digits become ASCII.
pub fn normalise_ticket_number(raw: &str) -> String {
    raw.chars()
        .filter_map(|c| {
            let ascii = match c as u32 {
                0x0660..=0x0669 => char::from_digit(c as u32 - 0x0660, 10)?,
                0x06F0..=0x06F9 => char::from_digit(c as u32 - 0x06F0, 10)?,
                _ => c,
            };
            ascii.is_ascii_alphanumeric().then(|| ascii.to_ascii_uppercase())
        })
        .take(12)
        .collect()
}

/// The board's error banner for a failed change, from the pager's error code;
/// `forbidden` is what a 403 means for this kind of change.
pub fn board_error(code: Option<&str>, status: Option<u16>, forbidden: &'static str) -> &'static str {
    match code {
        Some("invalid_label") => "invalidLabel",
        Some("label_taken") => "labelTaken",
        Some("invalid_transition") | Some("not_an_order") => "invalidTransition",
        Some("invalid_review_url") => "invalidReviewUrl",
        Some("order_status_refused") => "orderRefused",
        Some("order_not_found") => "orderGone",
        Some("invalid_menu_order_types") | Some("invalid_capacity") | Some("invalid_busy_mode") => {
            "invalidOrderSettings"
        }
        _ if status == Some(403) => forbidden,
        _ => "actionFailed",
    }
}

const RESERVED_SLUGS: &[&str] = &[
    "automations", "webhooks", "menus", "menu", "create-item", "create-banner", "orders", "qr-codes",
    "design", "chat", "caret", "team", "roles", "audit", "notifications", "account", "billing", "theme",
    "help", "extensions", "store", "integrations", "insights", "flow", "crm", "erp", "finance", "hr",
    "recruit", "settings", "security", "api-keys", "pos", "b", "api", "auth", "login", "signup", "assets",
    "static", "public", "admin", "www", "app", "portal", "board", "display", "poster", "try", "setup", "t",
];
const SLUG_MAX: usize = 60;

pub fn normalise_slug(raw: &str) -> String {
    raw.trim().to_lowercase()
}

/// Lowercase letters, digits and inner dashes, not reserved.
pub fn is_slug_usable(slug: &str) -> bool {
    let b = slug.as_bytes();
    !b.is_empty()
        && slug.len() <= SLUG_MAX
        && b.iter().all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || *c == b'-')
        && b[0] != b'-'
        && b[b.len() - 1] != b'-'
        && !RESERVED_SLUGS.contains(&slug)
}

/// Slugs to try for a new venue: its name, then the name (or "venue") with a
/// short ending. A name without Latin letters starts from "venue".
pub fn slug_candidates(venue: &str, mut suffix: impl FnMut() -> String) -> Vec<String> {
    let mut base = String::new();
    let mut dash = false;
    for c in venue.to_lowercase().chars() {
        let c = fold_latin(c);
        if c.is_ascii_alphanumeric() {
            base.push(c);
            dash = false;
        } else if c != '\0' && !dash {
            base.push('-');
            dash = true;
        }
    }
    let base: String = base.chars().take(SLUG_MAX).collect::<String>().trim_matches('-').to_string();
    let usable = !base.is_empty() && !RESERVED_SLUGS.contains(&base.as_str());
    let stem = if base.is_empty() { "venue".to_string() } else { base.clone() };
    let mut out = if usable { vec![base] } else { vec![] };
    while out.len() < 5 {
        out.push(format!("{stem}-{}", suffix()));
    }
    out
}

/// NFKD for the accented Latin letters venue names use: the base letter, or
/// `\0` for a combining mark that should vanish.
fn fold_latin(c: char) -> char {
    match c {
        'à'..='å' => 'a',
        'ç' => 'c',
        'è'..='ë' => 'e',
        'ì'..='ï' => 'i',
        'ñ' => 'n',
        'ò'..='ö' => 'o',
        'ù'..='ü' => 'u',
        'ý' | 'ÿ' => 'y',
        '\u{300}'..='\u{36f}' => '\0',
        _ => c,
    }
}

/// Arabic-Indic digits as ASCII; only digits, a leading +, spaces and dashes stay.
pub fn normalise_phone(raw: &str) -> String {
    let ascii: String = raw
        .chars()
        .map(|c| match c as u32 {
            0x0660..=0x0669 => char::from_digit(c as u32 - 0x0660, 10).unwrap_or(c),
            0x06F0..=0x06F9 => char::from_digit(c as u32 - 0x06F0, 10).unwrap_or(c),
            _ => c,
        })
        .collect();
    let trimmed = ascii.trim();
    let plus = if trimmed.starts_with('+') { "+" } else { "" };
    let kept: String = trimmed.chars().filter(|c| c.is_ascii_digit() || c.is_whitespace() || *c == '-').collect();
    format!("{plus}{}", kept.split_whitespace().collect::<Vec<_>>().join(" "))
}

pub fn is_phone_valid(phone: &str) -> bool {
    (6..=15).contains(&phone.chars().filter(char::is_ascii_digit).count())
}

#[cfg(test)]
mod tests {
    use super::{
        board_error, capacity_choices, is_phone_valid, is_slug_usable, is_stale_answer, lanes,
        menu_order_types_patch, minutes_since, minutes_until, normalise_phone, normalise_ticket_number,
        not_answering, order_stage, parse_ms, phone_reach, shifted_eta, slug_candidates, Reach, Stage,
    };
    use rtylr_api::contracts::pager::v1::Ticket;
    use rtylr_api::Int64;

    const NOW: &str = "2026-12-10T12:00:00Z";

    fn ticket(status: &str, label_kind: &str) -> Ticket {
        Ticket { status: status.into(), label_kind: label_kind.into(), ..Default::default() }
    }

    #[test]
    fn parses_server_times() {
        assert_eq!(parse_ms("1970-01-01T00:00:01.5Z"), Some(1500));
        assert_eq!(parse_ms("1970-01-01T03:00:00+03:00"), Some(0));
        assert_eq!(parse_ms(""), None);
        assert_eq!(parse_ms("yesterday"), None);
        assert!(is_stale_answer("2026-12-10T12:00:03Z", "2026-12-10T12:00:00Z"));
        assert!(!is_stale_answer("2026-12-10T12:00:00Z", "2026-12-10T12:00:03Z"));
        assert!(!is_stale_answer("", NOW));
    }

    #[test]
    fn minutes_round_like_the_web() {
        assert_eq!(minutes_since("2026-12-10T11:57:30Z", NOW), 2);
        assert_eq!(minutes_since("2026-12-10T12:01:00Z", NOW), 0);
        assert_eq!(minutes_until("2026-12-10T12:04:01Z", NOW), Some(5));
        assert_eq!(minutes_until("2026-12-10T11:00:00Z", NOW), Some(0));
        assert_eq!(minutes_until("", NOW), None);
    }

    #[test]
    fn order_stages_and_transitions() {
        let walk_in = ticket("waiting", "number");
        assert_eq!(order_stage(&walk_in), None);
        let mut order = Ticket { order_id: Some(Int64(9)), order_status: "pending".into(), ..walk_in.clone() };
        assert_eq!(order_stage(&order), Some(Stage::Pending));
        assert_eq!(Stage::Pending.next(), "confirmed");
        assert_eq!(Stage::Ready.next(), "served");
        assert!(!Stage::Ready.can_cancel());
        order.order_status = "unknown".into();
        assert_eq!(order_stage(&order), Some(Stage::Confirmed));
        order.status = "ready".into();
        assert_eq!(order_stage(&order), Some(Stage::Ready));
    }

    #[test]
    fn lanes_put_pending_orders_first() {
        let a = Ticket { id: Int64(1), ..ticket("waiting", "number") };
        let b = Ticket {
            id: Int64(2),
            order_id: Some(Int64(5)),
            order_status: "pending".into(),
            ..ticket("waiting", "name")
        };
        let phone = Ticket { id: Int64(3), ..ticket("waiting", "") };
        let ready = Ticket { id: Int64(4), ..ticket("ready", "number") };
        let (new, waiting, done) = lanes(&[a, b, phone, ready]);
        assert_eq!(new.iter().map(|t| t.id.0).collect::<Vec<_>>(), vec![3]);
        assert_eq!(waiting.iter().map(|t| t.id.0).collect::<Vec<_>>(), vec![2, 1]);
        assert_eq!(done.iter().map(|t| t.id.0).collect::<Vec<_>>(), vec![4]);
    }

    #[test]
    fn eta_steps_stay_in_range() {
        assert_eq!(shifted_eta(None, -5), None);
        assert_eq!(shifted_eta(None, 5), Some(5));
        assert_eq!(shifted_eta(Some(3), -5), Some(1));
        assert_eq!(shifted_eta(Some(1), -5), None);
        assert_eq!(shifted_eta(Some(118), 15), Some(120));
    }

    #[test]
    fn reach_and_unanswered_rings() {
        let mut t = ticket("ready", "number");
        t.phone_seen_at = "2026-12-10T11:59:30Z".into();
        assert_eq!(phone_reach(&t, NOW), Reach::Page);
        t.phone_seen_at = "2026-12-10T11:50:00Z".into();
        t.push_on = true;
        assert_eq!(phone_reach(&t, NOW), Reach::Push);
        t.ready_at = "2026-12-10T11:58:00Z".into();
        assert!(not_answering(&t, NOW));
        t.reminded_at = "2026-12-10T11:59:30Z".into();
        assert!(!not_answering(&t, NOW));
        t.acknowledged_at = NOW.into();
        t.reminded_at.clear();
        assert!(!not_answering(&t, NOW));
    }

    #[test]
    fn settings_patches() {
        let current = vec!["pickup".to_string()];
        assert_eq!(menu_order_types_patch(&current, "self_service", true), "self_service,pickup");
        assert_eq!(menu_order_types_patch(&current, "pickup", false), "");
        assert_eq!(capacity_choices(7).iter().filter(|c| **c == 7).count(), 1);
        assert_eq!(capacity_choices(4).len(), 15);
    }

    #[test]
    fn errors_map_to_board_messages() {
        assert_eq!(board_error(Some("label_taken"), Some(409), "orderForbidden"), "labelTaken");
        assert_eq!(board_error(None, Some(403), "settingsAdminOnly"), "settingsAdminOnly");
        assert_eq!(board_error(None, Some(500), "orderForbidden"), "actionFailed");
    }

    #[test]
    fn typed_input_is_normalised() {
        assert_eq!(normalise_ticket_number("a-١٢ ۳x"), "A123X");
        assert_eq!(normalise_ticket_number("1234567890ABCDE"), "1234567890AB");
        assert_eq!(normalise_phone(" +961 (03) ١٢٣-456 "), "+961 03 123-456");
        assert!(is_phone_valid("+961 03 123"));
        assert!(!is_phone_valid("12345"));
    }

    #[test]
    fn slugs() {
        assert!(is_slug_usable("cafe-du-coin"));
        assert!(!is_slug_usable("-cafe"));
        assert!(!is_slug_usable("board"));
        assert!(!is_slug_usable("Cafe"));
        let mut n = 0;
        let mut next = || {
            n += 1;
            format!("x{n}")
        };
        assert_eq!(slug_candidates("Café du Coin!", &mut next)[0], "cafe-du-coin");
        let arabic = slug_candidates("مقهى", || "abcd".into());
        assert_eq!(arabic.len(), 5);
        assert_eq!(arabic[0], "venue-abcd");
        assert_eq!(slug_candidates("Board", || "z".into())[0], "board-z");
    }
}
