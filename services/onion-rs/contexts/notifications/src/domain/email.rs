use super::delivery::{html, localized, Notice};
use regex::{Captures, Regex};
use std::sync::LazyLock;

pub struct Rendered {
    pub subject: String,
    pub body: String,
    pub text: String,
}
pub fn text(body: &str) -> String {
    static RAW: LazyLock<Regex> = LazyLock::new(|| {
        Regex::new(r"(?is)<(?:style|script)\b[^>]*>.*?(?:</(?:style|script)\s*>|$)").unwrap()
    });
    static TAGS: LazyLock<Regex> = LazyLock::new(|| Regex::new("<[^>]+>").unwrap());
    TAGS.replace_all(&RAW.replace_all(body, " "), " ")
        .replace("&nbsp;", "\u{a0}")
        .replace("&#43;", "+")
        .replace("&#34;", "\"")
        .replace("&#39;", "'")
        .replace("&lt;", "<")
        .replace("&gt;", ">")
        .replace("&amp;", "&")
        .trim()
        .into()
}
pub fn render(
    rows: &[&Notice],
    language: &str,
    business: &str,
    digest: bool,
    links: &[(String, String)],
    portal: &str,
) -> Rendered {
    let (lang, dir, c) = localized(language);
    let copy = |key: &str| c[key].as_str().unwrap_or_default();
    let business = if business.is_empty() {
        "RTYLR"
    } else {
        business
    };
    let single = !digest && rows.len() == 1;
    let (heading, subject) = if digest {
        (
            copy("digestHeading").into(),
            copy("digestSubject").replace("%s", business),
        )
    } else if single {
        let title = rows[0].sentence(c);
        (title.clone(), title)
    } else {
        let count = rows.len().to_string();
        (
            copy("manyHeading").replace("%d", &count),
            copy("manySubject")
                .replace("%d", &count)
                .replace("%s", business),
        )
    };
    let mut items = String::new();
    for row in rows {
        let quote = row.quote();
        let sentence = if single {
            String::new()
        } else {
            format!(
                r##"<p style="margin:0 0 4px;font-size:15px;line-height:1.55;color:#131313;">{}</p>"##,
                row.format_sentence(c, true)
            )
        };
        let quote = if quote.is_empty() {
            String::new()
        } else {
            format!(
                r##"<p style="margin:0 0 6px;font-size:14px;line-height:1.55;color:#5c5c5c;">“{}”</p>"##,
                html(&quote)
            )
        };
        let link = if row.link.starts_with('/') && !row.link.starts_with("//") {
            format!(
                r##" · <a href="{}" class="item-link" style="color:#131313;font-weight:600;">{}</a>"##,
                html(&format!("{portal}{}", row.link)),
                html(copy("open"))
            )
        } else {
            String::new()
        };
        let meta = html(&row.meta(c));
        items.push_str(&format!(r##"
<table role="presentation" class="item-rule" width="100%" cellpadding="0" cellspacing="0" style="border-top:1px solid #ececec;">
  <tr>
    <td style="padding:14px 0;">
      {sentence}
      {quote}
      <p style="margin:0;font-size:13px;line-height:1.5;color:#8a8a8a;">{meta}{link}</p>
    </td>
  </tr>
</table>
"##));
    }
    let mut footer = String::new();
    for (event, url) in links {
        if let Some(label) = c["events"][event.as_str()].as_str() {
            footer.push_str(&format!(
                r#"<p class="fallback"><a href="{}">{}</a></p>"#,
                html(url),
                html(&copy("stop").replace("%s", label))
            ))
        }
    }
    static SLOTS: LazyLock<Regex> = LazyLock::new(|| Regex::new("@([A-Z0-9]+)@").unwrap());
    let content = SLOTS.replace_all(
        include_str!("notice.html").trim_end(),
        |m: &Captures<'_>| match &m[1] {
            "HEADING" => html(&heading),
            "ITEMS" => items.clone(),
            "LINKS" => footer.clone(),
            "WHY" => html(copy("why")),
            "SETTINGS" => html(copy("settings")),
            "OPENALL" => html(copy("openAll")),
            _ => unreachable!(),
        },
    );
    let body = layout(lang, dir, &subject, &content);
    Rendered {
        subject,
        text: text(&body),
        body,
    }
}
pub fn layout(lang: &str, dir: &str, subject: &str, content: &str) -> String {
    static SLOTS: LazyLock<Regex> = LazyLock::new(|| Regex::new("@([A-Z0-9]+)@").unwrap());
    SLOTS.replace_all(concat!(include_str!("email.html"),"\n"),|m:&Captures<'_>|match &m[1]{
        "LANG"=>lang.into(),"DIR"=>dir.into(),"ALIGN"=>if lang=="ar"{"right"}else{"left"}.into(),
        "FONT" if lang=="ar"=>r#"<link href="https://fonts.googleapis.com/css2?family=IBM+Plex+Sans+Arabic:wght@400;600&display=swap" rel="stylesheet" />"#.into(),
        "FONT"=>String::new(),"SUBJECT"=>html(subject),"BODY"=>content.into(),
        key=>" ".repeat(key.trim_start_matches("SPACE").parse().unwrap()),
    }).into_owned()
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn escapes_untrusted_values_and_keeps_plain_text() {
        let row = Notice {
            event: "flow.task.mentioned".into(),
            subject: "@LINKS@ <script>".into(),
            body: "<a> & +".into(),
            ..Default::default()
        };
        let mail = render(&[&row], "ar", "", true, &[], "");
        assert!(mail.body.contains("dir=\"rtl\"") && mail.body.contains("@LINKS@ &lt;script&gt;"));
        assert!(mail.text.contains("<a> & +") && !mail.text.contains("@media"));
    }
}
