use base64::{
    engine::general_purpose::{STANDARD, URL_SAFE_NO_PAD},
    Engine,
};
use hmac::{Hmac, Mac};
use onion_platform::email::{escape, queue::Message};
use sha2::{Digest, Sha256};
pub struct SigningKey([u8; 32]);
impl SigningKey {
    pub fn new(secret: &str) -> Self {
        Self(Sha256::digest(format!("crm-unsubscribe:{secret}")).into())
    }
    fn mac(&self, payload: &[u8]) -> Hmac<Sha256> {
        let mut mac = Hmac::<Sha256>::new_from_slice(&self.0).expect("SHA256 key");
        mac.update(b"crm-unsubscribe-v1:");
        mac.update(payload);
        mac
    }
    pub fn token(&self, b: i64, id: i64) -> String {
        let payload = format!("{b}.{id}");
        let mac = self.mac(payload.as_bytes()).finalize().into_bytes();
        format!(
            "{}.{}",
            URL_SAFE_NO_PAD.encode(payload),
            URL_SAFE_NO_PAD.encode(mac)
        )
    }
    pub fn parse(&self, token: &str) -> Option<(i64, i64)> {
        let (raw, sig) = token.split_once('.')?;
        let payload = URL_SAFE_NO_PAD.decode(raw).ok()?;
        self.mac(&payload)
            .verify_slice(&URL_SAFE_NO_PAD.decode(sig).ok()?)
            .ok()?;
        let (b, id) = std::str::from_utf8(&payload).ok()?.split_once('.')?;
        let pair = (b.parse().ok()?, id.parse().ok()?);
        (pair.0 > 0 && pair.1 > 0).then_some(pair)
    }
}
#[derive(Debug)]
pub enum DeliveryError {
    Missing,
    MissingSegment,
    Address,
    Incomplete,
    Conflict,
    Storage,
}
impl From<sqlx::Error> for DeliveryError {
    fn from(_: sqlx::Error) -> Self {
        Self::Storage
    }
}
pub struct Sender {
    pub name: String,
    pub address: String,
    pub reply: String,
}
pub struct Member {
    pub id: i64,
    pub first: String,
    pub last: String,
    pub email: String,
    pub points: i64,
    pub tier: String,
}
pub struct Audience {
    pub members: Vec<Member>,
    pub total: i64,
}
pub struct Draft {
    pub id: i64,
    pub segment: Option<i64>,
    pub subject: String,
    pub content: String,
}
fn from(name: &str) -> String {
    let addr = "<noreply@voxire.com>";
    if name.is_empty() {
        return addr.into();
    }
    if name.bytes().all(|c| (32..=126).contains(&c)) {
        return format!(
            "\"{}\" {addr}",
            name.replace('\\', "\\\\").replace('"', "\\\"")
        );
    }
    let mut words = Vec::new();
    let mut rest = name;
    while !rest.is_empty() {
        let mut end = rest.len().min(45);
        while !rest.is_char_boundary(end) {
            end -= 1;
        }
        words.push(format!("=?utf-8?b?{}?=", STANDARD.encode(&rest[..end])));
        rest = &rest[end..];
    }
    format!("{} {addr}", words.join(" "))
}
pub fn render(c: &Draft, s: &Sender, m: &Member, url: &str) -> Message {
    let points = m.points.to_string();
    let merge = |text: &str| {
        let mut text = text.to_string();
        for (key, value) in [
            ("first_name", &m.first),
            ("last_name", &m.last),
            ("points", &points),
            ("tier", &m.tier),
            ("business_name", &s.name),
        ] {
            text = text
                .replace(&format!("{{{{{key}}}}}"), value)
                .replace(&format!("{{{{ {key} }}}}"), value);
        }
        text
    };
    let body = merge(&c.content);
    let text=format!("{body}\n\n--\nYou are receiving this because you agreed to hear from {}.\n{}\n{}\nUnsubscribe: {url}",s.name,s.name,s.address);
    let paragraphs = body
        .replace("\r\n", "\n")
        .split("\n\n")
        .filter(|v| !v.trim().is_empty())
        .map(|v| {
            format!(
                r#"<p style="margin:0 0 16px;line-height:1.6">{}</p>"#,
                escape(v).replace('\n', "<br>")
            )
        })
        .collect::<String>();
    let name = escape(&s.name);
    let html = format!(
        r#"<!doctype html><html><body style="margin:0;padding:24px;background:#f6f6f6;font-family:Helvetica,Arial,sans-serif;color:#111"><div style="max-width:560px;margin:0 auto;background:#fff;border-radius:8px;padding:28px;font-size:15px">{paragraphs}</div><p style="max-width:560px;margin:16px auto 0;font-size:12px;color:#777;line-height:1.5;text-align:center">You are receiving this because you agreed to hear from {name}.<br>{name} · {}<br><a href="{}" style="color:#777">Unsubscribe</a></p></body></html>"#,
        escape(&s.address),
        escape(url)
    );
    Message {
        to: m.email.clone(),
        subject: merge(&c.subject).replace('\n', " "),
        html,
        text,
        from: from(&s.name),
        reply_to: s.reply.clone(),
        dedupe_key: format!("crm-campaign:{}:{}", c.id, m.id),
        priority: 1,
    }
}
