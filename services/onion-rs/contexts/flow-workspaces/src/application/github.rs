use super::{Caller, Workspaces};
use crate::domain::github::{
    Connection, Error, Installation, TaskPullRequest, UserLink, MAX_PROJECT_REPOSITORIES,
    STATUS_ACTIVE, STATUS_REMOVED, STATUS_SUSPENDED, STATUS_UNKNOWN,
};
use chrono::{DateTime, Duration, Utc};
use onion_platform::github::{Client, Config, Error as PlatformError};
use rand::RngCore;

const STATE_TTL_MINUTES: i64 = 10;
const CLOCK_SKEW_MINUTES: i64 = 2;

pub fn webhook_secret_from_env() -> Vec<u8> {
    let raw = std::env::var("GITHUB_APP_WEBHOOK_SECRET").unwrap_or_default();
    raw.trim().as_bytes().to_vec()
}

pub fn from_env() -> Option<Client> {
    let app_id = std::env::var("GITHUB_APP_ID")
        .unwrap_or_default()
        .trim()
        .to_owned();
    let slug = std::env::var("GITHUB_APP_SLUG")
        .unwrap_or_default()
        .trim()
        .to_owned();
    let raw_pem = std::env::var("GITHUB_APP_PRIVATE_KEY").unwrap_or_default();
    let mut pem = raw_pem.trim().to_owned();
    if !pem.is_empty() && !pem.contains('\n') {
        pem = pem.replace("\\n", "\n");
    }
    if app_id.is_empty() && slug.is_empty() && pem.is_empty() {
        return None;
    }
    let mut client_id = std::env::var("GITHUB_APP_CLIENT_ID")
        .unwrap_or_default()
        .trim()
        .to_owned();
    let mut client_secret = std::env::var("GITHUB_APP_CLIENT_SECRET")
        .unwrap_or_default()
        .trim()
        .to_owned();
    if client_id.is_empty() != client_secret.is_empty() {
        eprintln!(
            "GitHub account linking needs both GITHUB_APP_CLIENT_ID and GITHUB_APP_CLIENT_SECRET; linking stays off"
        );
        client_id.clear();
        client_secret.clear();
    }
    match Client::new(Config {
        app_id,
        slug,
        private_key_pem: pem.into_bytes(),
        client_id,
        client_secret,
        api_url: String::new(),
        web_url: String::new(),
    }) {
        Ok(client) => Some(client),
        Err(error) => {
            eprintln!("GitHub App is not configured correctly: {error}");
            None
        }
    }
}

fn nonce() -> String {
    let mut bytes = [0u8; 12];
    rand::thread_rng().fill_bytes(&mut bytes);
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

fn platform_error(error: PlatformError) -> Error {
    match error {
        PlatformError::NotFound => Error::InstallationNotFound,
        PlatformError::AuthorizationFailed => Error::AuthorizationFailed,
        PlatformError::Unavailable => Error::Unavailable,
    }
}

impl Workspaces {
    fn github_client(&self) -> Result<&Client, Error> {
        self.github.as_ref().ok_or(Error::NotConfigured)
    }
    async fn github_installation_status(&self, installation_id: i64) -> String {
        let Some(client) = self.github.as_ref() else {
            return STATUS_UNKNOWN.into();
        };
        match client.get_installation(installation_id).await {
            Ok(info) if info.suspended => STATUS_SUSPENDED.into(),
            Ok(_) => STATUS_ACTIVE.into(),
            Err(PlatformError::NotFound) => STATUS_REMOVED.into(),
            Err(_) => STATUS_UNKNOWN.into(),
        }
    }
    pub async fn github_connection(&self, business: i64) -> Result<Connection, Error> {
        let configured = self.github.is_some();
        let Some(installation) = self.store.github_installation(business).await? else {
            return Ok(Connection {
                configured,
                connected: false,
                account_login: String::new(),
                account_type: String::new(),
                status: String::new(),
                connected_at: String::new(),
                last_webhook_at: String::new(),
                last_webhook_event: String::new(),
                linking_enabled: false,
            });
        };
        let mut status = if configured {
            self.github_installation_status(installation.installation_id)
                .await
        } else {
            STATUS_UNKNOWN.into()
        };
        if status == STATUS_UNKNOWN && installation.suspended {
            status = STATUS_SUSPENDED.into();
        }
        let linking_enabled =
            configured && self.github.as_ref().is_some_and(Client::linking_enabled);
        Ok(Connection {
            configured,
            connected: true,
            account_login: installation.account_login,
            account_type: installation.account_type,
            status,
            connected_at: installation.created_at,
            last_webhook_at: installation.last_webhook_at.unwrap_or_default(),
            last_webhook_event: installation.last_webhook_event,
            linking_enabled,
        })
    }
    fn verify_install_state(
        &self,
        client: &Client,
        state: &str,
        business: i64,
        user: i64,
    ) -> Result<DateTime<Utc>, Error> {
        let Some((payload, signature)) = state.rsplit_once('.') else {
            return Err(Error::InvalidState);
        };
        if payload.is_empty() || !client.verify_state_mac(payload, signature) {
            return Err(Error::InvalidState);
        }
        let parts = payload.split('.').collect::<Vec<_>>();
        if parts.len() != 4 {
            return Err(Error::InvalidState);
        }
        let state_business = parts[0].parse::<i64>().map_err(|_| Error::InvalidState)?;
        let state_user = parts[1].parse::<i64>().map_err(|_| Error::InvalidState)?;
        let issued_unix = parts[2].parse::<i64>().map_err(|_| Error::InvalidState)?;
        if state_business != business || state_user != user {
            return Err(Error::InvalidState);
        }
        let issued = DateTime::from_timestamp(issued_unix, 0).ok_or(Error::InvalidState)?;
        let now = Utc::now();
        if now.signed_duration_since(issued) > Duration::minutes(STATE_TTL_MINUTES)
            || issued > now + Duration::minutes(1)
        {
            return Err(Error::InvalidState);
        }
        Ok(issued)
    }
    fn verify_link_state(
        &self,
        client: &Client,
        state: &str,
        business: i64,
        user: i64,
    ) -> Result<(), Error> {
        let Some((payload, signature)) = state.rsplit_once('.') else {
            return Err(Error::InvalidState);
        };
        if payload.is_empty() || !client.verify_state_mac(payload, signature) {
            return Err(Error::InvalidState);
        }
        let parts = payload.split('.').collect::<Vec<_>>();
        if parts.len() != 5 || parts[0] != "link" {
            return Err(Error::InvalidState);
        }
        let state_business = parts[1].parse::<i64>().map_err(|_| Error::InvalidState)?;
        let state_user = parts[2].parse::<i64>().map_err(|_| Error::InvalidState)?;
        let issued_unix = parts[3].parse::<i64>().map_err(|_| Error::InvalidState)?;
        if state_business != business || state_user != user {
            return Err(Error::InvalidState);
        }
        let issued = DateTime::from_timestamp(issued_unix, 0).ok_or(Error::InvalidState)?;
        let now = Utc::now();
        if now.signed_duration_since(issued) > Duration::minutes(STATE_TTL_MINUTES)
            || issued > now + Duration::minutes(1)
        {
            return Err(Error::InvalidState);
        }
        Ok(())
    }
    pub fn start_github_install(&self, business: i64, user: i64) -> Result<String, Error> {
        let client = self.github_client()?;
        let payload = format!(
            "{}.{}.{}.{}",
            business,
            user,
            Utc::now().timestamp(),
            nonce()
        );
        let signature = client.state_mac(&payload);
        let state = format!("{payload}.{signature}");
        Ok(client.install_url(&state))
    }
    pub async fn complete_github_install(
        &self,
        business: i64,
        user: i64,
        installation_id: i64,
        state: &str,
    ) -> Result<Connection, Error> {
        let client = self.github_client()?;
        let issued_at = self.verify_install_state(client, state, business, user)?;
        let info = client
            .get_installation(installation_id)
            .await
            .map_err(platform_error)?;
        let existing = self.store.github_installation(business).await?;
        match existing {
            Some(existing) if existing.installation_id != installation_id => {
                return Err(Error::AlreadyConnected)
            }
            Some(_) => {
                self.store
                    .update_github_installation_account(
                        business,
                        installation_id,
                        &info.account_login,
                        &info.account_type,
                    )
                    .await?;
            }
            None => {
                let stale = info.created_at.map_or(true, |created| {
                    created < issued_at - Duration::minutes(CLOCK_SKEW_MINUTES)
                });
                if stale {
                    return Err(Error::InstallationStale);
                }
                self.store
                    .create_github_installation(
                        business,
                        installation_id,
                        &info.account_login,
                        &info.account_type,
                        user,
                    )
                    .await?;
            }
        }
        self.github_connection(business).await
    }
    pub async fn disconnect_github(&self, business: i64) -> Result<bool, Error> {
        let Some(installation) = self.store.github_installation(business).await? else {
            return Err(Error::NotConnected);
        };
        self.store.delete_github_installation(business).await?;
        let Some(client) = self.github.as_ref() else {
            return Ok(false);
        };
        match client
            .delete_installation(installation.installation_id)
            .await
        {
            Ok(()) | Err(PlatformError::NotFound) => Ok(true),
            Err(_) => Ok(false),
        }
    }
    async fn project_installation(
        &self,
        c: Caller,
        project: i64,
        admin: bool,
    ) -> Result<(Installation, &Client), Error> {
        let allowed = if admin {
            self.store
                .project_writer(c, project, true)
                .await
                .unwrap_or(false)
        } else {
            self.store.sees_project(c, project).await
        };
        if !allowed {
            return Err(Error::Denied);
        }
        let client = self.github_client()?;
        let installation = self
            .store
            .github_installation(c.business)
            .await?
            .ok_or(Error::NotConnected)?;
        Ok((installation, client))
    }
    pub async fn list_github_repositories(
        &self,
        c: Caller,
        project: i64,
    ) -> Result<Vec<onion_platform::github::Repository>, Error> {
        let (installation, client) = self.project_installation(c, project, true).await?;
        client
            .list_installation_repositories(installation.installation_id)
            .await
            .map_err(platform_error)
    }
    pub async fn list_project_repositories(
        &self,
        c: Caller,
        project: i64,
    ) -> Result<Vec<crate::domain::github::ProjectRepository>, Error> {
        if !self.store.sees_project(c, project).await {
            return Err(Error::Denied);
        }
        self.store
            .list_project_repositories(c.business, project)
            .await
    }
    pub async fn set_project_repositories(
        &self,
        c: Caller,
        project: i64,
        repository_ids: Vec<i64>,
    ) -> Result<Vec<crate::domain::github::ProjectRepository>, Error> {
        let (installation, client) = self.project_installation(c, project, true).await?;
        let mut wanted = Vec::new();
        let mut seen = std::collections::HashSet::new();
        for id in repository_ids {
            if seen.insert(id) {
                wanted.push(id);
            }
        }
        if wanted.len() > MAX_PROJECT_REPOSITORIES {
            return Err(Error::TooManyRepositories);
        }
        let mut picked = Vec::with_capacity(wanted.len());
        if !wanted.is_empty() {
            let available = client
                .list_installation_repositories(installation.installation_id)
                .await
                .map_err(platform_error)?;
            let by_id = available
                .into_iter()
                .map(|repo| (repo.id, repo))
                .collect::<std::collections::HashMap<_, _>>();
            for id in wanted {
                let repo = by_id.get(&id).ok_or(Error::RepositoryNotAllowed)?;
                picked.push((repo.id, repo.full_name.clone(), repo.private));
            }
        }
        self.store
            .replace_project_repositories(
                c.business,
                project,
                installation.installation_id,
                c.user,
                &picked,
            )
            .await?;
        self.store
            .list_project_repositories(c.business, project)
            .await
    }
    pub async fn github_user_link(&self, business: i64, user: i64) -> Result<UserLink, Error> {
        self.store
            .github_user_link(business, user)
            .await?
            .ok_or(Error::NotLinked)
    }
    pub async fn start_github_link(&self, business: i64, user: i64) -> Result<String, Error> {
        let client = self
            .github
            .as_ref()
            .filter(|client| client.linking_enabled())
            .ok_or(Error::LinkNotConfigured)?;
        if self.store.github_installation(business).await?.is_none() {
            return Err(Error::NotConnected);
        }
        let payload = format!(
            "link.{business}.{user}.{}.{}",
            Utc::now().timestamp(),
            nonce()
        );
        let signature = client.state_mac(&payload);
        let state = format!("{payload}.{signature}");
        let challenge = client.code_challenge(&state);
        Ok(client.authorize_url(&state, &challenge))
    }
    pub async fn complete_github_link(
        &self,
        business: i64,
        user: i64,
        code: &str,
        state: &str,
    ) -> Result<UserLink, Error> {
        let client = self
            .github
            .as_ref()
            .filter(|client| client.linking_enabled())
            .ok_or(Error::LinkNotConfigured)?;
        self.verify_link_state(client, state, business, user)?;
        if self.store.github_installation(business).await?.is_none() {
            return Err(Error::NotConnected);
        }
        let token = client
            .exchange_code(code, &client.code_verifier(state))
            .await
            .map_err(platform_error)?;
        let github_user = client.get_user(&token).await.map_err(platform_error)?;
        self.store
            .replace_github_user_link(
                business,
                user,
                github_user.id,
                &github_user.login,
                &github_user.avatar_url,
            )
            .await?;
        self.github_user_link(business, user).await
    }
    pub async fn unlink_github(&self, business: i64, user: i64) -> Result<(), Error> {
        self.store.delete_github_user_link(business, user).await
    }
    pub async fn list_task_pull_requests(
        &self,
        c: Caller,
        task: i64,
    ) -> Result<Vec<TaskPullRequest>, Error> {
        if !self.store.task_visible(c, task).await {
            return Err(Error::Denied);
        }
        let with_previews = self.store.previews_enabled(c).await?;
        self.store
            .github_task_pull_requests(c.business, task, with_previews)
            .await
    }
}
