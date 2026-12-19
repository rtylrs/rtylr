const BASE_TEMPLATE: &str =
    include_str!("../../../../onion/internal/platform/email/templates/base.html");
const INVITATION_TEMPLATE: &str = include_str!(
    "../../../../onion/internal/platform/email/templates/templates/team/invitation.html"
);
const ACCESS_REQUEST_TEMPLATE: &str = include_str!(
    "../../../../onion/internal/platform/email/templates/templates/team/access_request.html"
);

fn escape(value: &str) -> String {
    value
        .replace('&', "&amp;")
        .replace('\'', "&#39;")
        .replace('+', "&#43;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&#34;")
}

fn button(url: &str, label: &str) -> String {
    let url = escape(url);
    let label = escape(label);
    format!(
        r##"<table role="presentation" cellpadding="0" cellspacing="0" style="margin:24px 0 4px;">
  <tr>
    <td class="btn-cell" bgcolor="#131313" style="border-radius:10px;background:#131313;">
      <a href="{url}" class="btn" target="_blank" style="display:inline-block;padding:13px 24px;border-radius:10px;background:#131313;color:#ffffff;font-size:15px;font-weight:600;line-height:20px;text-decoration:none;font-family:'DM Sans',-apple-system,BlinkMacSystemFont,'Segoe UI',Roboto,Helvetica,Arial,sans-serif;">{label}</a>
    </td>
  </tr>
</table>"##
    )
}

fn base_layout(subject: &str, body: &str) -> String {
    let template = BASE_TEMPLATE
        .split("{{define \"button\"}}")
        .next()
        .unwrap_or(BASE_TEMPLATE);
    template
        .replace("{{langOf .}}", "en")
        .replace("{{dirOf .}}", "ltr")
        .replace("{{alignOf .}}", "left")
        .replace(
            "{{if eq (langOf .) \"ar\"}}<link href=\"https://fonts.googleapis.com/css2?family=IBM+Plex+Sans+Arabic:wght@400;600&display=swap\" rel=\"stylesheet\" />{{end}}",
            "",
        )
        .replace("{{.Subject}}", &escape(subject))
        .replace("{{appURL \"landing\"}}", onion_platform::config::LANDING_URL)
        .replace("{{template \"body\" .}}", body)
}

fn html_to_text(markup: &str) -> String {
    static RAW: std::sync::LazyLock<regex::Regex> = std::sync::LazyLock::new(|| {
        regex::Regex::new(r"(?is)<(?:style|script)\b[^>]*>.*?(?:</(?:style|script)\s*>|$)").unwrap()
    });
    static TAGS: std::sync::LazyLock<regex::Regex> =
        std::sync::LazyLock::new(|| regex::Regex::new(r"<[^>]+>").unwrap());
    let stripped = RAW.replace_all(markup, " ");
    let text = TAGS.replace_all(&stripped, " ");
    unescape_html(&text).trim().to_string()
}

fn unescape_html(value: &str) -> String {
    value
        .replace("&middot;", "·")
        .replace("&nbsp;", "\u{a0}")
        .replace("&lt;", "<")
        .replace("&gt;", ">")
        .replace("&#34;", "\"")
        .replace("&#39;", "'")
        .replace("&#43;", "+")
        .replace("&amp;", "&")
}

pub fn invitation_subject(inviter_name: &str, business_name: &str) -> String {
    if !inviter_name.is_empty() && !business_name.is_empty() {
        format!("{inviter_name} invited you to join {business_name} on rtylr")
    } else if !business_name.is_empty() {
        format!("You're invited to join {business_name} on rtylr")
    } else if !inviter_name.is_empty() {
        format!("{inviter_name} invited you to rtylr")
    } else {
        "You're invited to rtylr".to_string()
    }
}

pub fn render_invitation(
    subject: &str,
    inviter_name: &str,
    business_name: &str,
    invite_link: &str,
    valid_days: i32,
) -> String {
    let heading = if !business_name.is_empty() {
        format!("Join {} on rtylr", escape(business_name))
    } else {
        "You're invited to rtylr".to_string()
    };
    let inviter = if !inviter_name.is_empty() {
        format!("<strong>{}</strong> invited you", escape(inviter_name))
    } else {
        "You've been invited".to_string()
    };
    let business = if !business_name.is_empty() {
        format!("<strong>{}</strong>", escape(business_name))
    } else {
        "a team".to_string()
    };
    let link = escape(invite_link);
    let expiry = if valid_days != 0 {
        format!("This invitation expires in {valid_days} days. ")
    } else {
        String::new()
    };
    let body = format!(
        r#"<h1>{heading}</h1>
<p>
  {inviter}
  to join {business} on rtylr, the one place
  for sales, customers, HR, finance and more.
</p>
<p>Accept to set your password and get started.</p>
{button}
<p class="fallback">
  Or paste this link into your browser:<br />
  <a href="{link}">{link}</a>
</p>
<p class="muted">
  {expiry}If you weren't expecting it,
  you can ignore this email.
</p>"#,
        button = button(invite_link, "Accept invitation")
    );
    let _ = INVITATION_TEMPLATE;
    base_layout(subject, &body)
}

pub fn render_access_request(
    subject: &str,
    requester_name: &str,
    requester_email: &str,
    app: &str,
    team_link: &str,
) -> String {
    let name = escape(requester_name);
    let email = escape(requester_email);
    let app = escape(app);
    let action = if !team_link.is_empty() {
        button(team_link, "Review in Team")
    } else {
        String::new()
    };
    let body = format!(
        r#"<h1>{name} wants access to {app}</h1>
<p><strong>{name}</strong> ({email}) asked for access to <strong>{app}</strong>. You can grant it from Team.</p>
{action}"#
    );
    let _ = ACCESS_REQUEST_TEMPLATE;
    base_layout(subject, &body)
}

pub async fn enqueue_invitation(
    pool: &sqlx::mysql::MySqlPool,
    to: &str,
    inviter_name: &str,
    business_name: &str,
    invite_link: &str,
) -> Result<(), String> {
    let subject = invitation_subject(inviter_name, business_name);
    let html = render_invitation(&subject, inviter_name, business_name, invite_link, 7);
    let text = html_to_text(&html);
    onion_platform::email::queue::enqueue(
        pool,
        &onion_platform::email::queue::Message {
            to: to.to_string(),
            subject,
            html,
            text,
            priority: 5,
            ..Default::default()
        },
    )
    .await
    .map_err(|error| error.to_string())
}

pub async fn enqueue_access_request(
    pool: &sqlx::mysql::MySqlPool,
    to: &str,
    requester_name: &str,
    requester_email: &str,
    app: &str,
) -> Result<(), String> {
    let app_upper = app.to_uppercase();
    let subject = format!("{requester_name} requested access to {app_upper}");
    let team_link = format!(
        "{}/team",
        onion_platform::config::HUB_APP_URL.trim_end_matches('/')
    );
    let html = render_access_request(
        &subject,
        requester_name,
        requester_email,
        &app_upper,
        &team_link,
    );
    let text = html_to_text(&html);
    onion_platform::email::queue::enqueue(
        pool,
        &onion_platform::email::queue::Message {
            to: to.to_string(),
            subject,
            html,
            text,
            priority: 1,
            ..Default::default()
        },
    )
    .await
    .map_err(|error| error.to_string())
}

pub async fn enqueue_test_email(
    pool: &sqlx::mysql::MySqlPool,
    to: &str,
    subject: &str,
    html: &str,
    from: &str,
    reply_to: &str,
) -> Result<(), String> {
    onion_platform::email::queue::enqueue(
        pool,
        &onion_platform::email::queue::Message {
            to: to.to_string(),
            subject: subject.to_string(),
            html: html.to_string(),
            from: from.to_string(),
            reply_to: reply_to.to_string(),
            priority: 5,
            ..Default::default()
        },
    )
    .await
    .map_err(|error| error.to_string())
}
