fn token(b: u8) -> bool {
    b.is_ascii_alphanumeric() || matches!(b, b'.' | b'_' | b'-')
}
fn prefix(text: &str) -> bool {
    text.as_bytes()
        .last()
        .is_none_or(|b| !token(*b) && *b != b'@')
}
pub fn usernames(text: &str) -> std::collections::BTreeSet<String> {
    text.match_indices('@')
        .filter_map(|(i, _)| {
            let tail = &text[i + 1..];
            if !prefix(&text[..i])
                || !tail
                    .as_bytes()
                    .first()
                    .is_some_and(u8::is_ascii_alphanumeric)
            {
                return None;
            }
            let len = tail.bytes().take_while(|b| token(*b)).count();
            Some(tail[..len].to_ascii_lowercase())
        })
        .collect()
}
pub fn contains(text: &str, name: &str, mention: bool) -> bool {
    if name.is_empty() {
        return false;
    }
    let word = if mention {
        format!("@{}", name.to_lowercase())
    } else {
        name.to_lowercase()
    };
    text.match_indices(&word).any(|(i, _)| {
        let before = &text[..i];
        let after = &text[i + word.len()..];
        (if mention {
            prefix(before)
        } else {
            !before
                .chars()
                .next_back()
                .is_some_and(char::is_alphanumeric)
        }) && !after.chars().next().is_some_and(char::is_alphanumeric)
    })
}
