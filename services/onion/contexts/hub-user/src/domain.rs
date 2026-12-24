use serde::{Deserialize, Serialize};
use url::Url;

const AVATAR_PALETTE_SIZE: i32 = 12;
const AVATAR_STYLE_MOODS: &str = "rtylr-moods";

const AVATAR_STYLES: &[&str] = &[
    "notionists",
    "lorelei",
    "personas",
    "micah",
    "avataaars",
    "adventurer",
    "big-smile",
    "thumbs",
    "croodles",
    "glass",
    "cameo",
    "shadows",
    "cutouts",
    "voxel-art",
    "line-face",
    "voxel-bot",
    "slice",
    "gaze",
    "stack",
    "patchwork",
    AVATAR_STYLE_MOODS,
];

const AVATAR_MOODS: &[&str] = &[
    "stone-face",
    "this-is-fine",
    "side-eye",
    "galaxy-brain",
    "stonks",
    "mind-blown",
    "facepalm",
    "deal-with-it",
    "shrug",
    "smug",
    "thinking",
    "nervous-sweat",
];

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Avatar {
    pub kind: String,
    pub url: String,
    pub style: String,
    pub seed: String,
    pub color: Option<i32>,
    pub emoji: String,
}

impl Avatar {
    pub fn validate(&self, photo_base: &str) -> bool {
        match self.kind.as_str() {
            "photo" => is_cdn_file(&self.url, photo_base),
            "illustrated" => {
                AVATAR_STYLES.contains(&self.style.as_str())
                    && avatar_seed_valid(&self.seed)
                    && (self.style != AVATAR_STYLE_MOODS
                        || AVATAR_MOODS.contains(&self.seed.as_str()))
            }
            "initials" => valid_color(self.color),
            "emoji" => valid_color(self.color) && is_emoji(&self.emoji),
            _ => false,
        }
    }

    pub fn normalized(&self) -> Avatar {
        match self.kind.as_str() {
            "photo" => Avatar {
                kind: self.kind.clone(),
                url: self.url.clone(),
                ..Default::default()
            },
            "illustrated" => Avatar {
                kind: self.kind.clone(),
                style: self.style.clone(),
                seed: self.seed.clone(),
                ..Default::default()
            },
            "initials" => Avatar {
                kind: self.kind.clone(),
                color: self.color,
                ..Default::default()
            },
            _ => Avatar {
                kind: self.kind.clone(),
                emoji: self.emoji.clone(),
                color: self.color,
                ..Default::default()
            },
        }
    }
}

pub fn readable_avatar(stored: Option<Avatar>, photo_base: &str) -> Option<Avatar> {
    let stored = stored?;
    if !stored.validate(photo_base) {
        return None;
    }
    Some(stored.normalized())
}

fn valid_color(color: Option<i32>) -> bool {
    color.is_some_and(|value| (0..AVATAR_PALETTE_SIZE).contains(&value))
}

fn is_cdn_file(raw: &str, base: &str) -> bool {
    if raw.is_empty() || base.is_empty() || raw.len() > 1024 {
        return false;
    }
    let Ok(url) = Url::parse(raw) else {
        return false;
    };
    if url.username() != "" || url.password().is_some() {
        return false;
    }
    if url.query().is_some_and(|query| !query.is_empty())
        || url.fragment().is_some_and(|fragment| !fragment.is_empty())
    {
        return false;
    }
    let base_trimmed = base.trim_end_matches('/');
    let Ok(base_url) = Url::parse(base_trimmed) else {
        return false;
    };
    let Some(base_host) = base_url.host_str().filter(|host| !host.is_empty()) else {
        return false;
    };
    if url.scheme() != base_url.scheme()
        || url.host_str() != Some(base_host)
        || url.port() != base_url.port()
    {
        return false;
    }
    let base_path = base_url.path().trim_end_matches('/');
    let path = url
        .path()
        .strip_prefix(base_path)
        .unwrap_or_else(|| url.path());
    let Some(name) = path.strip_prefix("/files/") else {
        return false;
    };
    (8..=64).contains(&name.len())
        && name
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || byte == b'-')
}

fn avatar_seed_valid(seed: &str) -> bool {
    (1..=64).contains(&seed.len())
        && seed
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || byte == b'_' || byte == b'-')
}

fn is_emoji(value: &str) -> bool {
    if value.is_empty() || value.len() > 32 {
        return false;
    }
    let mut pictograph = false;
    for character in value.chars() {
        let code = character as u32;
        if code < 0x80 && character != '#' && character != '*' && !character.is_ascii_digit() {
            return false;
        }
        if character.is_alphabetic() || character.is_whitespace() || character.is_control() {
            return false;
        }
        if code >= 0x2000 {
            pictograph = true;
        }
    }
    pictograph && value.chars().count() <= 10
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
struct StoredAvatar {
    kind: String,
    #[serde(skip_serializing_if = "String::is_empty")]
    url: String,
    #[serde(skip_serializing_if = "String::is_empty")]
    style: String,
    #[serde(skip_serializing_if = "String::is_empty")]
    seed: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    color: Option<i32>,
    #[serde(skip_serializing_if = "String::is_empty")]
    emoji: String,
}

pub fn encode_avatar(avatar: &Avatar) -> Result<String, String> {
    let normalized = avatar.normalized();
    serde_json::to_string(&StoredAvatar {
        kind: normalized.kind,
        url: normalized.url,
        style: normalized.style,
        seed: normalized.seed,
        color: normalized.color,
        emoji: normalized.emoji,
    })
    .map_err(|error| error.to_string())
}

pub fn decode_avatar(stored: &str) -> Option<Avatar> {
    if stored.trim().is_empty() {
        return None;
    }
    let stored: StoredAvatar = serde_json::from_str(stored).ok()?;
    Some(Avatar {
        kind: stored.kind,
        url: stored.url,
        style: stored.style,
        seed: stored.seed,
        color: stored.color,
        emoji: stored.emoji,
    })
}

#[derive(Debug, Clone, Default)]
pub struct UserRecord {
    pub id: i64,
    pub email: String,
    pub full_name: String,
    pub password_hash: String,
    pub is_console_admin: bool,
    pub is_banned: bool,
    pub token_epoch: i64,
    pub business_id: i64,
    pub onboarded: bool,
    pub avatar: Option<String>,
}

#[derive(Debug, Clone)]
pub struct Profile {
    pub id: i64,
    pub email: String,
    pub full_name: String,
    pub business_id: i64,
    pub business_name: String,
    pub is_console_admin: bool,
    pub onboarded: bool,
    pub effective_access: Option<onion_platform::authorization::EffectiveAccess>,
    pub provisioning_status: Option<onion_platform::authorization::ProvisioningStatus>,
    pub avatar: Option<Avatar>,
}

#[derive(Debug, Clone)]
pub enum UserError {
    InvalidCredentials,
    BusinessAccessDenied,
    AvatarInvalid,
    UserNotFound,
    Other(String),
}

impl std::fmt::Display for UserError {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::InvalidCredentials => formatter.write_str("invalid credentials"),
            Self::BusinessAccessDenied => formatter.write_str("business access denied"),
            Self::AvatarInvalid => formatter.write_str("invalid avatar"),
            Self::UserNotFound => formatter.write_str("user not found"),
            Self::Other(message) => formatter.write_str(message),
        }
    }
}

impl std::error::Error for UserError {}

#[derive(Debug, Clone)]
pub enum OnboardError {
    NameRequired,
    NameTaken,
    Other(String),
}

impl std::fmt::Display for OnboardError {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::NameRequired => formatter.write_str("business name is required"),
            Self::NameTaken => formatter.write_str("business name already taken"),
            Self::Other(message) => formatter.write_str(message),
        }
    }
}

impl std::error::Error for OnboardError {}

#[derive(Debug, Clone)]
pub enum SwitchBusinessError {
    AccessDenied,
    InvalidCredentials,
    Other(String),
}

impl std::fmt::Display for SwitchBusinessError {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::AccessDenied => formatter.write_str("business access denied"),
            Self::InvalidCredentials => formatter.write_str("invalid credentials"),
            Self::Other(message) => formatter.write_str(message),
        }
    }
}

impl std::error::Error for SwitchBusinessError {}

pub fn validate_password(password: &str) -> bool {
    if password.len() < 8 || password.len() > 72 {
        return false;
    }
    let has_upper = password.bytes().any(|byte| byte.is_ascii_uppercase());
    let has_lower = password.bytes().any(|byte| byte.is_ascii_lowercase());
    let has_digit = password.bytes().any(|byte| byte.is_ascii_digit());
    has_upper && has_lower && has_digit
}

pub fn validate_full_name(full_name: &str) -> bool {
    full_name.trim().len() >= 2 && full_name.chars().count() <= 255
}
