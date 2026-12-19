use std::sync::LazyLock;

use onion_platform::email::escape;
use regex::Regex;

const BASE: &str = include_str!("templates/base.html");
const VERIFY_BODY: &str = include_str!("templates/email_verification.html");
const RESET_BODY: &str = include_str!("templates/password_reset.html");
const WELCOME_BODY: &str = include_str!("templates/welcome.html");

static RAW_TEXT: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"(?is)<(?:style|script)\b[^>]*>.*?(?:</(?:style|script)\s*>|$)").unwrap()
});
static TAGS: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"<[^>]+>").unwrap());

fn button(url: &str, label: &str) -> String {
    format!(
        r##"<table role="presentation" cellpadding="0" cellspacing="0" style="margin:24px 0 4px;">
  <tr>
    <td class="btn-cell" bgcolor="#131313" style="border-radius:10px;background:#131313;">
      <a href="{}" class="btn" target="_blank" style="display:inline-block;padding:13px 24px;border-radius:10px;background:#131313;color:#ffffff;font-size:15px;font-weight:600;line-height:20px;text-decoration:none;font-family:'DM Sans',-apple-system,BlinkMacSystemFont,'Segoe UI',Roboto,Helvetica,Arial,sans-serif;">{}</a>
    </td>
  </tr>
</table>"##,
        escape(url),
        escape(label)
    )
}

fn layout(subject: &str, body: &str) -> String {
    let mut template = BASE.to_string();
    if let Some(index) = template.find("{{define \"button\"}}") {
        template.truncate(index);
    }
    template = template
        .replace("{{langOf .}}", "en")
        .replace("{{dirOf .}}", "ltr")
        .replace("{{alignOf .}}", "left")
        .replace("{{.Subject}}", &escape(subject))
        .replace(
            "{{if eq (langOf .) \"ar\"}}<link href=\"https://fonts.googleapis.com/css2?family=IBM+Plex+Sans+Arabic:wght@400;600&display=swap\" rel=\"stylesheet\" />{{end}}",
            "",
        )
        .replace("{{appURL \"landing\"}}", "https://rtylr.com")
        .replace("{{appURL \"hub\"}}", "https://portal.rtylr.com")
        .replace("{{template \"body\" .}}", body)
        .replace("{{appURL \"auth\"}}", "https://sso.rtylr.com");
    template
}

fn body_of(raw: &str) -> String {
    raw.trim()
        .strip_prefix("{{define \"body\"}}")
        .unwrap_or(raw)
        .strip_suffix("{{end}}")
        .unwrap_or(raw)
        .trim()
        .to_string()
}

pub fn render_verification(verify_link: &str, code: &str) -> String {
    let mut body = body_of(VERIFY_BODY);
    body = body.replace(
        "{{template \"button\" (action .VerifyLink \"Verify my email\")}}",
        &button(verify_link, "Verify my email"),
    );
    body = body
        .replace("{{.VerifyLink}}", &escape(verify_link))
        .replace("{{.Code}}", &escape(code));
    layout("Verify your rtylr email address", &body)
}

pub fn render_password_reset(reset_link: &str) -> String {
    let mut body = body_of(RESET_BODY);
    body = body.replace(
        "{{template \"button\" (action .ResetLink \"Reset password\")}}",
        &button(reset_link, "Reset password"),
    );
    body = body.replace("{{.ResetLink}}", &escape(reset_link));
    layout("Reset your rtylr password", &body)
}

pub fn render_welcome(name: &str) -> String {
    let mut body = body_of(WELCOME_BODY);
    body = body.replace(
        "{{template \"button\" (action (appURL \"hub\") \"Get started\")}}",
        &button("https://portal.rtylr.com", "Get started"),
    );
    body = body.replace("{{.Name}}", &escape(name));
    layout("Welcome to rtylr", &body)
}

fn unescape_html(value: &str) -> String {
    value
        .replace("&amp;", "&")
        .replace("&lt;", "<")
        .replace("&gt;", ">")
        .replace("&quot;", "\"")
        .replace("&#34;", "\"")
        .replace("&#39;", "'")
        .replace("&apos;", "'")
        .replace("&middot;", "·")
        .replace("&mdash;", "—")
}

pub fn html_to_text(markup: &str) -> String {
    let without_raw = RAW_TEXT.replace_all(markup, " ");
    let without_tags = TAGS.replace_all(&without_raw, " ");
    unescape_html(&without_tags).trim().to_string()
}
