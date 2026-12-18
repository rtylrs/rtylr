use chrono::{Datelike, NaiveDate, NaiveDateTime};
use serde_json::Value;
use std::sync::LazyLock;

pub fn localized(lang: &str) -> (&'static str, &'static str, &'static Value) {
    static EN: LazyLock<Value> =
        LazyLock::new(|| serde_json::from_str(include_str!("../en.json")).unwrap());
    static AR: LazyLock<Value> =
        LazyLock::new(|| serde_json::from_str(include_str!("../ar.json")).unwrap());
    static FR: LazyLock<Value> =
        LazyLock::new(|| serde_json::from_str(include_str!("../fr.json")).unwrap());
    match lang {
        "ar" => ("ar", "rtl", &AR),
        "fr" => ("fr", "ltr", &FR),
        _ => ("en", "ltr", &EN),
    }
}

#[derive(Default)]
pub struct Notice {
    pub id: i64,
    pub business: i64,
    pub user: i64,
    pub app: String,
    pub event: String,
    pub title: String,
    pub body: String,
    pub actor_id: i64,
    pub actor: String,
    pub subject: String,
    pub context: String,
    pub link: String,
    pub handled: bool,
    pub breakthrough: bool,
    pub created: NaiveDateTime,
}

fn date(c: &Value, value: &str) -> String {
    let Ok(day) = NaiveDate::parse_from_str(value, "%Y-%m-%d") else {
        return value.into();
    };
    let month = c["months"][day.month0() as usize]
        .as_str()
        .unwrap_or_default();
    if c["months"][0] == "Jan" {
        format!("{month} {}", day.day())
    } else {
        format!("{} {month}", day.day())
    }
}
fn money(value: &str) -> String {
    let (number, currency) = value.trim().split_once(' ').unwrap_or((value.trim(), ""));
    let Ok(n) = number.parse::<f64>() else {
        return value.into();
    };
    let digits = format!("{:.2}", n.abs());
    let Some((whole, cents)) = digits.split_once('.') else {
        return value.into();
    };
    let mut out = String::new();
    if n < 0. {
        out.push('-')
    }
    for (i, d) in whole.chars().enumerate() {
        if i > 0 && (whole.len() - i) % 3 == 0 {
            out.push(',')
        }
        out.push(d)
    }
    out.push('.');
    out.push_str(cents);
    if !currency.is_empty() {
        out.push(' ');
        out.push_str(currency)
    }
    out
}
fn clip(value: &str, limit: usize) -> String {
    if value.chars().count() > limit {
        value.chars().take(limit - 1).chain(['…']).collect()
    } else {
        value.into()
    }
}
impl Notice {
    pub fn sentence(&self, c: &Value) -> String {
        self.format_sentence(c, false)
    }
    pub fn format_sentence(&self, c: &Value, markup: bool) -> String {
        let kind = match self.event.rsplit('.').next().unwrap_or_default() {
            "assigned" if self.event.ends_with(".lead.assigned") => "lead_assigned",
            "assigned" if self.event.ends_with(".deal.assigned") => "deal_assigned",
            "assigned" if self.actor_id == 0 => "assignedNoActor",
            "due_changed" if self.body.is_empty() => "due_cleared",
            other => other,
        };
        let Some(template) = c["sentences"][kind]
            .as_str()
            .filter(|_| !self.subject.is_empty())
        else {
            return if markup {
                format!("<strong>{}</strong>", escape(&self.title))
            } else {
                self.title.clone()
            };
        };
        let actor = if self.actor.is_empty() {
            c["someone"].as_str().unwrap_or_default()
        } else {
            &self.actor
        };
        let detail = match kind {
            "status_changed" => c["status"][self.body.as_str()]
                .as_str()
                .unwrap_or(&self.body)
                .to_owned(),
            "keyword" => self.title.clone(),
            "due_changed" => date(c, &self.body),
            "requested" | "approved" | "rejected" => {
                let line = self.body.lines().next().unwrap_or_default().trim();
                let (from, to) = line.split_once('/').unwrap_or((line, line));
                if from == to {
                    date(c, from)
                } else {
                    format!("{} – {}", date(c, from), date(c, to))
                }
            }
            "overdue" | "payment_received" => money(&self.body),
            _ => self.body.clone(),
        };
        let mut out = String::new();
        let mut rest = template;
        while let Some((prefix, slot)) = rest.split_once("%[") {
            out.push_str(prefix);
            let Some((key, tail)) = slot.split_once("]s") else {
                break;
            };
            let value = match key {
                "1" => actor,
                "2" => &self.subject,
                _ => &detail,
            };
            if markup {
                out.push_str(&format!(
                    r#"<strong dir="auto" style="unicode-bidi:isolate;">{}</strong>"#,
                    escape(value)
                ));
            } else {
                out.push_str(value)
            }
            rest = tail;
        }
        out.push_str(rest);
        out
    }
    pub fn quote(&self) -> String {
        let text = match self.event.rsplit('.').next() {
            Some("rejected") => self.body.split_once('\n').map_or("", |(_, reason)| reason),
            Some("mentioned" | "commented" | "keyword") => &self.body,
            _ => "",
        };
        clip(text.trim(), 240)
    }
    pub fn meta(&self, c: &Value) -> String {
        let app = c["apps"][self.app.as_str()].as_str().unwrap_or(&self.app);
        if self.context.is_empty() {
            app.into()
        } else {
            format!("{app} · {}", self.context)
        }
    }
}
pub fn escape(s: &str) -> String {
    s.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&#34;")
        .replace('\'', "&#39;")
}
pub fn html(s: &str) -> String {
    escape(s).replace('+', "&#43;")
}

#[derive(serde::Serialize)]
pub struct Payload {
    pub title: String,
    pub body: String,
    pub url: String,
    pub tag: String,
    pub lang: &'static str,
    pub dir: &'static str,
    pub count: usize,
}
pub fn payload(rows: &[&Notice], language: &str, portal: &str) -> Option<Payload> {
    let last = rows.last()?;
    let (lang, dir, c) = localized(language);
    let mut url = format!("{portal}/notifications");
    let count = rows.len();
    let (title, body) = if count == 1 {
        if last.link.starts_with('/') && !last.link.starts_with("//") {
            url = format!("{portal}{}", last.link)
        }
        let quote = last.quote();
        (
            last.sentence(c),
            if quote.is_empty() {
                last.meta(c)
            } else {
                quote
            },
        )
    } else {
        (
            c["manyHeading"].as_str()?.replace("%d", &count.to_string()),
            rows.iter()
                .take(3)
                .map(|r| r.sentence(c))
                .collect::<Vec<_>>()
                .join("\n"),
        )
    };
    Some(Payload {
        title: clip(&title, 120),
        body: clip(&body, 300),
        url,
        tag: format!("rtylr-{}", last.id),
        lang,
        dir,
        count,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn values_are_not_interpreted_as_placeholders() {
        let row = Notice {
            event: "flow.task.assigned".into(),
            actor_id: 1,
            actor: "%[2]s".into(),
            subject: "Report".into(),
            link: "//other.invalid".into(),
            ..Default::default()
        };
        let p = payload(&[&row], "en", "https://example.invalid").unwrap();
        assert_eq!(p.title, "%[2]s assigned you Report");
        assert_eq!(p.url, "https://example.invalid/notifications");
        let ar = payload(&[&row, &row], "ar", "").unwrap();
        assert_eq!(ar.dir, "rtl");
        assert_eq!(ar.body.lines().count(), 2);
    }
}
