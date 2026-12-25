use voxie_contracts::contracts::flow::task::v2::types::TaskLink;
pub fn classify(raw: &str) -> Option<(TaskLink, Option<String>)> {
    let raw = raw.trim();
    let (_, rest) = raw.split_once("://")?;
    if raw.len() > 2048
        || raw.chars().any(char::is_control)
        || rest.split(['/', '?', '#']).next()?.contains('@')
        || rest.starts_with('/')
        || rest.contains('\\')
    {
        return None;
    }
    let url = url::Url::parse(raw).ok()?;
    if !matches!(url.scheme(), "http" | "https")
        || !url.username().is_empty()
        || url.password().is_some()
    {
        return None;
    }
    let host = url.host_str()?.trim_start_matches("www.");
    let path = url
        .path_segments()?
        .filter(|s| !s.is_empty())
        .collect::<Vec<_>>();
    let number = |s: &str| s.len() <= 12 && s.bytes().all(|v| v.is_ascii_digit());
    let mut reference = host.to_owned();
    let mut api = None;
    let kind = match host {
        "github.com"
            if path.len() >= 4 && matches!(path[2], "pull" | "issues") && number(path[3]) =>
        {
            let pr = path[2] == "pull";
            let resource = if pr { "pulls" } else { "issues" };
            reference = format!("{}/{}#{}", path[0], path[1], path[3]);
            api = Some(format!(
                "https://api.github.com/repos/{}/{}/{resource}/{}",
                path[0], path[1], path[3]
            ));
            if pr {
                "github_pr"
            } else {
                "github_issue"
            }
        }
        h if h.starts_with("gitlab.") => match path.iter().position(|s| *s == "-") {
            Some(i)
                if i >= 2
                    && path.len() > i + 2
                    && number(path[i + 2])
                    && matches!(path[i + 1], "merge_requests" | "issues") =>
            {
                let mr = path[i + 1] == "merge_requests";
                reference = format!(
                    "{}{}{}",
                    path[..i].join("/"),
                    if mr { "!" } else { "#" },
                    path[i + 2]
                );
                if mr {
                    "gitlab_mr"
                } else {
                    "gitlab_issue"
                }
            }
            _ => "generic",
        },
        h if h == "figma.com" || h.ends_with(".figma.com") => "figma",
        h if h == "vercel.com" || h.ends_with(".vercel.app") => "vercel",
        h if h == "netlify.com" || h.ends_with(".netlify.app") => "netlify",
        h if h == "sentry.io" || h.ends_with(".sentry.io") => "sentry",
        "docs.google.com" => "google_docs",
        _ => "generic",
    };
    let mut normalized = url.to_string();
    if url.path() == "/" && !rest.split(['?', '#']).next()?.contains('/') {
        normalized.remove(url[..url::Position::BeforePath].len());
    }
    Some((
        TaskLink {
            url: normalized,
            kind: kind.into(),
            r#ref: reference,
            ..Default::default()
        },
        api,
    ))
}
/// Normalises an http(s) URL that Flow stores from outside input (GitHub
/// deployments, releases and bot comments), returning None when it is not a
/// safe absolute web address.
pub fn web_url(raw: &str) -> Option<String> {
    let raw = raw.trim();
    if raw.is_empty() || raw.len() > 2048 || raw.chars().any(char::is_control) {
        return None;
    }
    let (_, rest) = raw.split_once("://")?;
    if rest.is_empty() || rest.starts_with('/') || rest.contains('\\') {
        return None;
    }
    if rest.split(['/', '?', '#']).next()?.contains('@') {
        return None;
    }
    let url = url::Url::parse(raw).ok()?;
    if !matches!(url.scheme(), "http" | "https")
        || url.host_str().is_none_or(str::is_empty)
        || !url.username().is_empty()
        || url.password().is_some()
    {
        return None;
    }
    let mut normalized = url.to_string();
    if url.path() == "/" && !rest.split(['?', '#']).next()?.contains('/') {
        normalized.remove(url[..url::Position::BeforePath].len());
    }
    Some(normalized)
}

/// A web link no longer than `max_chars`, the size of the column that keeps
/// it. One that does not fit is left out rather than cut, as a cut link leads
/// nowhere, and so that it never fails the write of the row around it.
pub fn web_url_within(raw: &str, max_chars: usize) -> Option<String> {
    web_url(raw).filter(|link| link.chars().count() <= max_chars)
}
pub fn label(link: &TaskLink) -> &str {
    if !link.title.is_empty() {
        &link.title
    } else if link.kind != "generic" && !link.r#ref.is_empty() {
        &link.r#ref
    } else {
        &link.url
    }
}
fn clean(s: &str) -> String {
    s.split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
        .chars()
        .take(300)
        .collect()
}
pub fn preview(link: &mut TaskLink, github: bool, data: &[u8]) {
    if github {
        let Ok(v) = serde_json::from_slice::<serde_json::Value>(data) else {
            return;
        };
        link.title = clean(v["title"].as_str().unwrap_or_default());
        let state = v["state"].as_str().unwrap_or_default();
        link.state = if v["merged_at"].as_str().is_some_and(|s| !s.is_empty()) {
            "merged"
        } else if state == "open" && v["draft"] == true {
            "draft"
        } else {
            state
        }
        .into();
        return;
    }
    use quick_xml::events::Event;
    let mut reader = quick_xml::Reader::from_reader(data);
    reader.config_mut().check_end_names = false;
    let mut title = String::new();
    let mut inside = false;
    loop {
        match reader.read_event() {
            Ok(Event::Start(tag) | Event::Empty(tag)) => {
                let name = tag.name();
                let name = name.as_ref();
                if name.eq_ignore_ascii_case(b"body") {
                    break;
                }
                if name.eq_ignore_ascii_case(b"title") {
                    inside = title.is_empty()
                }
                if name.eq_ignore_ascii_case(b"meta") {
                    let mut og = false;
                    let mut content = String::new();
                    for attr in tag.html_attributes().flatten() {
                        let key = attr.key.as_ref();
                        let value = String::from_utf8_lossy(&attr.value);
                        if key.eq_ignore_ascii_case(b"name")
                            || key.eq_ignore_ascii_case(b"property")
                        {
                            og = value.eq_ignore_ascii_case("og:title")
                        }
                        if key.eq_ignore_ascii_case(b"content") {
                            content = value.into_owned()
                        }
                    }
                    if og && !content.trim().is_empty() {
                        title = content;
                        break;
                    }
                }
            }
            Ok(Event::End(tag)) if tag.name().as_ref().eq_ignore_ascii_case(b"title") => {
                inside = false
            }
            Ok(Event::Text(t)) if inside => title.push_str(&String::from_utf8_lossy(&t)),
            Ok(Event::GeneralRef(t)) if inside => {
                title.push('&');
                title.push_str(&String::from_utf8_lossy(&t));
                title.push(';')
            }
            Ok(Event::Eof) | Err(_) => break,
            _ => {}
        }
    }
    link.title =
        clean(&quick_xml::escape::unescape(&title).unwrap_or_else(|_| title.as_str().into()));
}
