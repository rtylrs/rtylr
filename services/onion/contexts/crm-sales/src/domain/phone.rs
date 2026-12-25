//! Whether two phone numbers, as people typed them, are the same number.
//! "03 849 744", "+961 3 849 744" and "00961 (0)3 849744" are.
use super::digits;

/// Digits every spelling of a number ends with, short enough to skip any
/// prefix. Candidates share it; `same` decides.
pub fn tail(raw: &str) -> String {
    let digits = digits(raw);
    digits[digits.len().saturating_sub(7)..].into()
}

/// Length of the country calling code these digits start with. Codes never
/// prefix one another, so the first digits settle it.
fn code_length(digits: &str) -> usize {
    match digits.as_bytes() {
        [b'1' | b'7', ..] => 1,
        [b'2', b'0' | b'7', ..]
        | [b'3', b'0'..=b'4' | b'6' | b'9', ..]
        | [b'4', b'0' | b'1' | b'3'..=b'9', ..]
        | [b'5', b'1'..=b'8', ..]
        | [b'6', b'0'..=b'6', ..]
        | [b'8', b'1' | b'2' | b'4' | b'6', ..]
        | [b'9', b'0'..=b'5' | b'8', ..] => 2,
        _ => 3,
    }
}

/// The ways to read a number: its country code, if written, and the rest
/// without a leading zero.
fn readings(raw: &str) -> Vec<(Option<String>, String)> {
    let all = digits(raw);
    let split = |digits: &str| {
        let (code, rest) = digits.split_at_checked(code_length(digits))?;
        let rest = rest.trim_start_matches('0');
        (rest.len() >= 7).then(|| (Some(code.to_string()), rest.to_string()))
    };
    if raw.trim_start().starts_with('+') {
        return split(&all).into_iter().collect();
    }
    if let Some(international) = all.strip_prefix("00") {
        return split(international).into_iter().collect();
    }
    let local = all.trim_start_matches('0');
    let mut readings = Vec::new();
    if local.len() >= 7 {
        readings.push((None, local.to_string()));
    }
    // A country code typed without its plus. Shorter numbers are read as local
    // only: 71 557 918 is a Lebanese mobile, not a Russian number.
    let code = code_length(&all);
    if !all.starts_with('0') && all.len() >= if code == 3 { 10 } else { 11 } {
        readings.extend(split(&all));
    }
    readings
}

fn same(a: &str, b: &str) -> bool {
    let (left, right) = (digits(a), digits(b));
    if left.is_empty() || right.is_empty() {
        return false;
    }
    left == right
        || readings(a).iter().any(|(code, number)| {
            readings(b).iter().any(|(other, same)| {
                number == same && (code == other || code.is_none() || other.is_none())
            })
        })
}

/// The lead that has this number. A local number that fits leads in two
/// countries fits neither: a second lead is easier to fix than a wrong merge.
pub fn find<'a>(raw: &str, leads: impl IntoIterator<Item = (&'a str, i64)>) -> Option<i64> {
    let matches: Vec<_> = leads
        .into_iter()
        .filter(|(phone, _)| same(raw, phone))
        .collect();
    let (first, id) = *matches.first()?;
    matches
        .iter()
        .find(|(phone, _)| digits(phone) == digits(raw))
        .map(|(_, id)| *id)
        .or_else(|| {
            matches
                .iter()
                .all(|(phone, _)| same(first, phone))
                .then_some(id)
        })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn spellings_of_one_number_are_the_same() {
        for (a, b) in [
            ("03 849 744", "+961 3 849 744"),
            ("3849744", "00961 3 849744"),
            ("03849744", "9613849744"),
            ("+961 (0)3 849-744", "+9613849744"),
            ("71557918", "+961 71 557 918"),
            ("050 123 4567", "+971501234567"),
            ("(626) 833-0100", "1+6268330100"),
            ("12345", "123 45"),
        ] {
            assert!(same(a, b), "{a} {b}");
            assert!(same(b, a), "{b} {a}");
            assert_eq!(tail(a), tail(b));
        }
    }

    #[test]
    fn different_numbers_stay_apart() {
        for (a, b) in [
            ("+961 3 849 744", "+966 3 849 744"),
            ("+961 71 557 918", "01 557 918"),
            ("71557918", "01557918"),
            ("03 849 744", "03 849 745"),
            ("49744", "03849744"),
            ("", ""),
            ("-", "+961 3 849 744"),
        ] {
            assert!(!same(a, b), "{a} {b}");
        }
    }

    #[test]
    fn a_local_number_that_fits_two_countries_matches_neither() {
        let lebanon = ("+961 3 849 744", 1);
        let elsewhere = ("+966 3 849 744", 2);
        assert_eq!(find("03849744", [lebanon]), Some(1));
        assert_eq!(find("03849744", [lebanon, elsewhere]), None);
        assert_eq!(find("+9663849744", [lebanon, elsewhere]), Some(2));
        assert_eq!(
            find("03849744", [lebanon, elsewhere, ("03 849 744", 3)]),
            Some(3)
        );
        assert_eq!(find("03849744", [lebanon, ("9613849744", 4)]), Some(1));
        assert_eq!(find("", [lebanon]), None);
    }
}
