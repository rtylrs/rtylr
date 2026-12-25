use base64::{engine::general_purpose::URL_SAFE_NO_PAD, Engine};
use chrono::{DateTime, Utc};
use jsonwebtoken::{encode, Algorithm, EncodingKey, Header};
use percent_encoding::{utf8_percent_encode, NON_ALPHANUMERIC};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use subtle::ConstantTimeEq;

const API_VERSION: &str = "2022-11-28";
const PER_PAGE: usize = 100;
const MAX_REPOSITORY_PAGES: usize = 10;
const DEFAULT_API_URL: &str = "https://api.github.com";
const DEFAULT_WEB_URL: &str = "https://github.com";
const PATH_ESCAPE: &percent_encoding::AsciiSet = &NON_ALPHANUMERIC
    .remove(b'-')
    .remove(b'.')
    .remove(b'_')
    .remove(b'~');

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Error {
    NotFound,
    Unavailable,
    AuthorizationFailed,
}

pub struct Config {
    pub app_id: String,
    pub slug: String,
    pub private_key_pem: Vec<u8>,
    pub client_id: String,
    pub client_secret: String,
    pub api_url: String,
    pub web_url: String,
}

pub struct InstallationInfo {
    pub id: i64,
    pub account_login: String,
    pub account_type: String,
    pub created_at: Option<DateTime<Utc>>,
    pub suspended: bool,
}

pub struct Repository {
    pub id: i64,
    pub full_name: String,
    pub private: bool,
}

pub struct User {
    pub id: i64,
    pub login: String,
    pub avatar_url: String,
}

pub struct Client {
    app_id: String,
    slug: String,
    key: EncodingKey,
    client_id: String,
    client_secret: String,
    api_url: String,
    web_url: String,
    http: reqwest::Client,
    state_key: [u8; 32],
}

fn trimmed(value: &str) -> String {
    value.trim().to_owned()
}

#[derive(Serialize)]
struct Claims {
    iss: String,
    iat: i64,
    exp: i64,
}

#[derive(Deserialize)]
struct InstallationAccount {
    login: String,
    #[serde(rename = "type")]
    kind: String,
}

#[derive(Deserialize)]
struct InstallationPayload {
    id: i64,
    account: InstallationAccount,
    created_at: Option<String>,
    suspended_at: Option<serde_json::Value>,
}

impl Client {
    pub fn new(config: Config) -> Result<Self, String> {
        let app_id = trimmed(&config.app_id);
        let slug = trimmed(&config.slug);
        if app_id.is_empty() || slug.is_empty() {
            return Err("github app id and slug are required".into());
        }
        let key = EncodingKey::from_rsa_pem(&config.private_key_pem)
            .map_err(|e| format!("parse github app private key: {e}"))?;
        let api_url = trimmed(&config.api_url);
        let web_url = trimmed(&config.web_url);
        let http = reqwest::Client::builder()
            .timeout(std::time::Duration::from_secs(10))
            .build()
            .map_err(|e| e.to_string())?;
        let mut digest = Sha256::new();
        digest.update(b"rtylr-flow-github-install-state\0");
        digest.update(&config.private_key_pem);
        let digest = digest.finalize();
        let mut state_key = [0u8; 32];
        state_key.copy_from_slice(&digest);
        Ok(Self {
            app_id,
            slug,
            key,
            client_id: trimmed(&config.client_id),
            client_secret: trimmed(&config.client_secret),
            api_url: if api_url.is_empty() {
                DEFAULT_API_URL.into()
            } else {
                api_url.trim_end_matches('/').to_owned()
            },
            web_url: if web_url.is_empty() {
                DEFAULT_WEB_URL.into()
            } else {
                web_url.trim_end_matches('/').to_owned()
            },
            http,
            state_key,
        })
    }

    pub fn linking_enabled(&self) -> bool {
        !self.client_id.is_empty() && !self.client_secret.is_empty()
    }

    pub fn install_url(&self, state: &str) -> String {
        let slug = utf8_percent_encode(&self.slug, PATH_ESCAPE).to_string();
        let query = url::form_urlencoded::Serializer::new(String::new())
            .append_pair("state", state)
            .finish();
        format!("{}/apps/{slug}/installations/new?{query}", self.web_url)
    }

    pub fn authorize_url(&self, state: &str, challenge: &str) -> String {
        let query = url::form_urlencoded::Serializer::new(String::new())
            .append_pair("client_id", &self.client_id)
            .append_pair("code_challenge", challenge)
            .append_pair("code_challenge_method", "S256")
            .append_pair("state", state)
            .finish();
        format!("{}/login/oauth/authorize?{query}", self.web_url)
    }

    pub fn state_mac(&self, payload: &str) -> String {
        let key = ring::hmac::Key::new(ring::hmac::HMAC_SHA256, &self.state_key);
        let tag = ring::hmac::sign(&key, payload.as_bytes());
        URL_SAFE_NO_PAD.encode(tag.as_ref())
    }

    pub fn verify_state_mac(&self, payload: &str, signature: &str) -> bool {
        let expected = self.state_mac(payload);
        expected.as_bytes().ct_eq(signature.as_bytes()).into()
    }

    pub fn code_verifier(&self, state: &str) -> String {
        let key = ring::hmac::Key::new(ring::hmac::HMAC_SHA256, &self.state_key);
        let tag = ring::hmac::sign(&key, format!("pkce\x00{state}").as_bytes());
        URL_SAFE_NO_PAD.encode(tag.as_ref())
    }

    pub fn code_challenge(&self, state: &str) -> String {
        let verifier = self.code_verifier(state);
        URL_SAFE_NO_PAD.encode(Sha256::digest(verifier.as_bytes()))
    }

    fn app_jwt(&self) -> Result<String, Error> {
        let now = Utc::now().timestamp();
        encode(
            &Header::new(Algorithm::RS256),
            &Claims {
                iss: self.app_id.clone(),
                iat: now - 60,
                exp: now + 9 * 60,
            },
            &self.key,
        )
        .map_err(|_| Error::Unavailable)
    }

    async fn api_get(
        &self,
        path: &str,
        token: &str,
        map_not_found: bool,
    ) -> Result<reqwest::Response, Error> {
        self.api_send(reqwest::Method::GET, path, token, map_not_found)
            .await
    }

    async fn api_send(
        &self,
        method: reqwest::Method,
        path: &str,
        token: &str,
        map_not_found: bool,
    ) -> Result<reqwest::Response, Error> {
        let response = self
            .http
            .request(method, format!("{}{path}", self.api_url))
            .header("Accept", "application/vnd.github+json")
            .header("Authorization", format!("Bearer {token}"))
            .header("X-GitHub-Api-Version", API_VERSION)
            .header("User-Agent", "rtylr-flow")
            .send()
            .await
            .map_err(|_| Error::Unavailable)?;
        let status = response.status().as_u16();
        if map_not_found && status == 404 {
            return Err(Error::NotFound);
        }
        if !(200..=299).contains(&status) {
            return Err(Error::Unavailable);
        }
        Ok(response)
    }

    async fn decode<T: for<'de> Deserialize<'de>>(response: reqwest::Response) -> Result<T, Error> {
        let bytes = response.bytes().await.map_err(|_| Error::Unavailable)?;
        serde_json::from_slice(&bytes).map_err(|_| Error::Unavailable)
    }

    pub async fn get_installation(&self, installation_id: i64) -> Result<InstallationInfo, Error> {
        let token = self.app_jwt()?;
        let response = self
            .api_get(
                &format!("/app/installations/{installation_id}"),
                &token,
                true,
            )
            .await?;
        let payload: InstallationPayload = Self::decode(response).await?;
        let created_at = match payload.created_at {
            None => None,
            Some(raw) => Some(
                DateTime::parse_from_rfc3339(&raw)
                    .map_err(|_| Error::Unavailable)?
                    .with_timezone(&Utc),
            ),
        };
        Ok(InstallationInfo {
            id: payload.id,
            account_login: payload.account.login,
            account_type: payload.account.kind,
            created_at,
            suspended: payload.suspended_at.is_some_and(|value| !value.is_null()),
        })
    }

    pub async fn delete_installation(&self, installation_id: i64) -> Result<(), Error> {
        let token = self.app_jwt()?;
        self.api_send(
            reqwest::Method::DELETE,
            &format!("/app/installations/{installation_id}"),
            &token,
            true,
        )
        .await?;
        Ok(())
    }

    /// A token for one installation. It lasts an hour, so the caller can use
    /// one for several calls instead of asking GitHub for a new one each time.
    pub async fn installation_token(&self, installation_id: i64) -> Result<String, Error> {
        let token = self.app_jwt()?;
        let response = self
            .api_send(
                reqwest::Method::POST,
                &format!("/app/installations/{installation_id}/access_tokens"),
                &token,
                true,
            )
            .await?;
        #[derive(Deserialize)]
        struct TokenPayload {
            #[serde(default)]
            token: String,
        }
        let payload: TokenPayload = Self::decode(response).await?;
        if payload.token.is_empty() {
            return Err(Error::Unavailable);
        }
        Ok(payload.token)
    }

    pub async fn list_installation_repositories(
        &self,
        installation_id: i64,
    ) -> Result<Vec<Repository>, Error> {
        let token = self.installation_token(installation_id).await?;
        let mut repositories = Vec::new();
        for page in 1..=MAX_REPOSITORY_PAGES {
            let response = self
                .api_get(
                    &format!("/installation/repositories?per_page={PER_PAGE}&page={page}"),
                    &token,
                    true,
                )
                .await?;
            #[derive(Deserialize)]
            struct RepositoryPayload {
                id: i64,
                full_name: String,
                #[serde(default, rename = "private")]
                private: bool,
            }
            #[derive(Deserialize)]
            struct ListPayload {
                #[serde(default)]
                total_count: i64,
                #[serde(default)]
                repositories: Vec<RepositoryPayload>,
            }
            let payload: ListPayload = Self::decode(response).await?;
            for repo in &payload.repositories {
                repositories.push(Repository {
                    id: repo.id,
                    full_name: repo.full_name.clone(),
                    private: repo.private,
                });
            }
            if payload.repositories.len() < PER_PAGE
                || repositories.len() as i64 >= payload.total_count
            {
                break;
            }
        }
        Ok(repositories)
    }

    /// Whether `head` contains `base`, asked with a token from
    /// `installation_token`.
    pub async fn commit_contains(
        &self,
        token: &str,
        repo_full_name: &str,
        base: &str,
        head: &str,
    ) -> Result<bool, Error> {
        let Some((owner, repo)) = repo_full_name.split_once('/') else {
            return Err(Error::Unavailable);
        };
        if owner.is_empty() || repo.is_empty() || base.is_empty() || head.is_empty() {
            return Err(Error::Unavailable);
        }
        let path = format!(
            "/repos/{}/{}/compare/{}...{}",
            utf8_percent_encode(owner, PATH_ESCAPE),
            utf8_percent_encode(repo, PATH_ESCAPE),
            utf8_percent_encode(base, PATH_ESCAPE),
            utf8_percent_encode(head, PATH_ESCAPE)
        );
        let response = self.api_get(&path, token, true).await?;
        #[derive(Deserialize)]
        struct ComparePayload {
            #[serde(default)]
            status: String,
        }
        let payload: ComparePayload = Self::decode(response).await?;
        Ok(payload.status == "ahead" || payload.status == "identical")
    }

    async fn web_form(&self, url: String, form: String) -> Result<reqwest::Response, Error> {
        let response = self
            .http
            .post(url)
            .header("Content-Type", "application/x-www-form-urlencoded")
            .header("Accept", "application/json")
            .header("User-Agent", "rtylr-flow")
            .body(form)
            .send()
            .await
            .map_err(|_| Error::Unavailable)?;
        let status = response.status().as_u16();
        if status == 401 {
            return Err(Error::AuthorizationFailed);
        }
        if !(200..=299).contains(&status) {
            return Err(Error::Unavailable);
        }
        Ok(response)
    }

    pub async fn exchange_code(&self, code: &str, verifier: &str) -> Result<String, Error> {
        let form = url::form_urlencoded::Serializer::new(String::new())
            .append_pair("client_id", &self.client_id)
            .append_pair("client_secret", &self.client_secret)
            .append_pair("code", code)
            .append_pair("code_verifier", verifier)
            .finish();
        let response = self
            .web_form(format!("{}/login/oauth/access_token", self.web_url), form)
            .await?;
        #[derive(Deserialize)]
        struct TokenPayload {
            #[serde(default)]
            access_token: String,
            #[serde(default)]
            error: String,
        }
        let payload: TokenPayload = Self::decode(response).await?;
        if !payload.error.is_empty() || payload.access_token.is_empty() {
            return Err(Error::AuthorizationFailed);
        }
        Ok(payload.access_token)
    }

    pub async fn get_user(&self, token: &str) -> Result<User, Error> {
        let response = self
            .http
            .get(format!("{}/user", self.api_url))
            .header("Accept", "application/vnd.github+json")
            .header("Authorization", format!("Bearer {token}"))
            .header("X-GitHub-Api-Version", API_VERSION)
            .header("User-Agent", "rtylr-flow")
            .send()
            .await
            .map_err(|_| Error::Unavailable)?;
        let status = response.status().as_u16();
        if status == 401 {
            return Err(Error::AuthorizationFailed);
        }
        if !(200..=299).contains(&status) {
            return Err(Error::Unavailable);
        }
        #[derive(Deserialize)]
        struct UserPayload {
            #[serde(default)]
            id: i64,
            #[serde(default)]
            login: String,
            #[serde(default)]
            avatar_url: String,
        }
        let payload: UserPayload = Self::decode(response).await?;
        if payload.id == 0 || payload.login.is_empty() {
            return Err(Error::Unavailable);
        }
        Ok(User {
            id: payload.id,
            login: payload.login,
            avatar_url: payload.avatar_url,
        })
    }
}
