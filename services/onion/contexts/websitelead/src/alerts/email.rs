use super::Lead;
use onion_platform::email::escape;
use regex::Regex;
use std::sync::LazyLock;

// "20K", "5k" or "10,000". Bare digits are phone numbers or dates, not budgets.
static BUDGET: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"(?i)(\d{1,3}(?:,\d{3})+)|(\d+)\s*k\b").expect("budget pattern"));

fn budget_thousands(budget: &str) -> f64 {
    BUDGET
        .captures_iter(budget)
        .filter_map(|m| match (m.get(1), m.get(2)) {
            (Some(full), _) => full
                .as_str()
                .replace(',', "")
                .parse::<f64>()
                .ok()
                .map(|n| n / 1000.0),
            (_, Some(k)) => k.as_str().parse().ok(),
            _ => None,
        })
        .fold(0.0, f64::max)
}

fn badge(budget: &str) -> String {
    let (label, colors) = match budget_thousands(budget) {
        n if n >= 15.0 => ("HOT", "background:#ef4444;color:#fff"),
        n if n >= 5.0 => ("WARM", "background:#f59e0b;color:#111"),
        _ => ("NEW", "background:rgba(99,198,189,0.2);color:#63c6bd"),
    };
    format!(
        r#"<span style="display:inline-block;{colors};font-size:11px;font-weight:700;padding:3px 10px;border-radius:20px;letter-spacing:0.05em;text-transform:uppercase;">{label}</span>"#
    )
}

fn row(label: &str, value: &str) -> String {
    let value = if value.is_empty() {
        r#"<span style="color:rgba(240,240,246,0.3);font-style:italic;">not provided</span>"#
    } else {
        value
    };
    format!(
        r#"
      <tr>
        <td style="padding:10px 0 10px 0;color:rgba(240,240,246,0.5);font-size:12px;font-weight:500;text-transform:uppercase;letter-spacing:0.06em;width:110px;vertical-align:top;">{label}</td>
        <td style="padding:10px 0 10px 12px;font-size:15px;color:#f0f0f6;vertical-align:top;">{value}</td>
      </tr>"#
    )
}

fn button(href: &str, label: &str, bg: &str, fg: &str) -> String {
    format!(
        r#"<a href="{href}" style="display:inline-block;background:{bg};color:{fg};padding:11px 22px;border-radius:8px;text-decoration:none;font-size:13px;font-weight:600;margin-right:10px;">{label}</a>"#
    )
}

fn link(scheme: &str, value: &str) -> String {
    let value = escape(value);
    format!(r#"<a href="{scheme}:{value}" style="color:#63c6bd;text-decoration:none;">{value}</a>"#)
}

fn one_line(value: &str) -> String {
    value.split_whitespace().collect::<Vec<_>>().join(" ")
}

pub(super) fn render(lead: &Lead) -> (String, String) {
    let kind = if lead.service == "contact" {
        "Contact message"
    } else {
        &lead.service
    };
    let mut subject = format!("[Lead #{}] {kind} from {}", lead.id, lead.name);
    if !lead.budget.is_empty() {
        subject = format!("{subject} - {}", lead.budget);
    }

    let name = escape(&lead.name);
    let mut rows = row("Name", &name);
    let mut buttons = String::new();
    // A quote can arrive with only a phone number.
    if lead.email.is_empty() {
        rows += &row("Email", "");
    } else {
        rows += &row("Email", &link("mailto", &lead.email));
        buttons += &button(
            &format!(
                "mailto:{}?subject=Re%3A%20Your%20Voxire%20Enquiry",
                escape(&lead.email)
            ),
            &format!("Reply to {name}"),
            "#63c6bd",
            "#111118",
        );
    }
    if !lead.phone.is_empty() {
        rows += &row("Phone", &link("tel", &lead.phone));
        let digits: String = lead.phone.chars().filter(char::is_ascii_digit).collect();
        let first: String = url::form_urlencoded::byte_serialize(lead.name.as_bytes()).collect();
        buttons += &button(
            &format!("tel:{}", escape(&lead.phone.replace(' ', ""))),
            &format!("Call {name}"),
            "rgba(255,255,255,0.08)",
            "#f0f0f6",
        );
        buttons += &button(
            &format!("https://wa.me/{digits}?text=Hi+{first}%2C+this+is+Voxire+following+up+on+your+request."),
            "WhatsApp",
            "#25d366",
            "#111118",
        );
    }
    for (label, value, always) in [
        ("Company", &lead.company, false),
        ("Service", &lead.service, true),
        ("Budget", &lead.budget, false),
        ("Source", &lead.source, false),
    ] {
        if always || !value.is_empty() {
            rows += &row(label, &escape(value));
        }
    }
    let brief = if lead.project.trim().is_empty() {
        String::new()
    } else {
        format!(
            r#"
    <div style="margin-top:24px;padding:18px 20px;background:rgba(99,198,189,0.07);border-radius:10px;border-left:3px solid #63c6bd;">
      <p style="font-size:11px;color:rgba(240,240,246,0.45);margin:0 0 8px 0;text-transform:uppercase;letter-spacing:0.06em;font-weight:500;">Message / Project Brief</p>
      <p style="font-size:14px;color:#f0f0f6;margin:0;line-height:1.7;white-space:pre-wrap;">{}</p>
    </div>"#,
            escape(&lead.project)
        )
    };
    let html = format!(
        r#"<!DOCTYPE html>
<html lang="en">
<body style="margin:0;padding:0;background:#0d0d14;font-family:-apple-system,BlinkMacSystemFont,'Segoe UI',Roboto,sans-serif;">
<div style="max-width:620px;margin:0 auto;padding:40px 16px;">
  <div style="display:flex;align-items:center;justify-content:space-between;margin-bottom:24px;">
    <span style="font-size:18px;font-weight:700;color:#63c6bd;letter-spacing:-0.01em;">Voxire</span>
    <span style="font-size:12px;color:rgba(240,240,246,0.35);">{received}</span>
  </div>
  <div style="background:#111118;border-radius:14px;padding:32px;border:1px solid rgba(255,255,255,0.06);">
    <div style="margin-bottom:6px;">
      <h2 style="font-size:20px;font-weight:700;margin:0 0 6px 0;color:#f0f0f6;">New {kind} &nbsp; {badge}</h2>
      <p style="font-size:13px;color:rgba(240,240,246,0.4);margin:0 0 28px 0;">Lead #{id} via voxire.com</p>
    </div>
    <div style="height:1px;background:rgba(255,255,255,0.07);margin-bottom:20px;"></div>
    <table style="width:100%;border-collapse:collapse;">{rows}
    </table>
    {brief}
    <div style="height:1px;background:rgba(255,255,255,0.07);margin:28px 0;"></div>
    <div>{buttons}</div>
  </div>
  <p style="font-size:12px;color:rgba(240,240,246,0.2);text-align:center;margin-top:24px;">Voxire lead management: voxire.com</p>
</div>
</body>
</html>"#,
        received = lead.received,
        kind = escape(kind),
        badge = badge(&lead.budget),
        id = lead.id,
    );
    (one_line(&subject), html)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn keeps_the_subject_and_escapes_visitor_text() {
        let lead = Lead {
            id: 7,
            name: "A <b>\r\nBcc: x".into(),
            phone: "+961 3 000 000".into(),
            service: "web".into(),
            budget: "$5k-$15k".into(),
            ..Default::default()
        };
        let (subject, html) = render(&lead);
        assert_eq!(subject, "[Lead #7] web from A <b> Bcc: x - $5k-$15k");
        assert!(!html.contains("<b>"));
        assert!(html.contains(">HOT<") && html.contains("https://wa.me/9613000000?"));
        assert!(!html.contains("mailto:"));
        let contact = Lead {
            id: 8,
            name: "B".into(),
            service: "contact".into(),
            ..Default::default()
        };
        assert_eq!(render(&contact).0, "[Lead #8] Contact message from B");
    }

    #[test]
    fn ignores_numbers_that_are_not_budgets() {
        for (budget, expected) in [
            ("10,000", 10.0),
            ("$8K - $20K", 20.0),
            ("71234567", 0.0),
            ("15 key pages", 0.0),
        ] {
            assert_eq!(budget_thousands(budget), expected, "{budget}");
        }
    }
}
