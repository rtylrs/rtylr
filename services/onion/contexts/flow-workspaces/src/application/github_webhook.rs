use super::Workspaces;
use crate::domain::github::{PREVIEWS_FLAG, RELEASES_FLAG};
use crate::domain::github_webhook::{
    deployment_state, github_pr_state, is_preview_bot, is_production_environment,
    parse_preview_comment, truncate_chars, CheckUpdate, CommentDeletion, DeploymentUpdate,
    MergedPullRequest, PullRequestUpdate, ReleaseUpdate, WebhookEffect, WebhookInstallation,
    WebhookOutcome, DEPLOYMENT_BUILDING, DEPLOYMENT_READY, DEPLOYMENT_SOURCE_BOT,
    DEPLOYMENT_SOURCE_GITHUB, MAX_CHECK_URL_LENGTH, RELEASE_SOURCE_DEPLOYMENT, RELEASE_SOURCE_TAG,
};
use crate::domain::links::{web_url, web_url_within};
use crate::domain::releases::{
    release_version_from_deployment, MAX_RELEASE_URL_LENGTH, MAX_RELEASE_VERSION_LENGTH,
};
use chrono::{DateTime, NaiveDateTime, Timelike, Utc};
use futures_util::StreamExt;
use serde::Deserialize;
use std::collections::HashSet;
use std::future::Future;
use std::time::Duration;
use tokio::time::Instant;

const GITHUB_REPOSITORY_LIST_CAP: usize = 1000;
const MAX_RELEASE_CANDIDATES: i64 = 50;
/// How many pull requests of one deploy are checked against GitHub at a time.
const RELEASE_CHECK_CONCURRENCY: usize = 10;
/// How long the checks of one deploy may take. GitHub drops a delivery that
/// is not answered within 10 seconds and does not send it again by itself.
const RELEASE_CHECK_BUDGET: Duration = Duration::from_secs(6);

#[derive(Debug)]
pub enum WebhookError {
    Payload,
    Processing,
}

impl From<sqlx::Error> for WebhookError {
    fn from(error: sqlx::Error) -> Self {
        eprintln!("Flow GitHub webhook storage failed: {error}");
        Self::Processing
    }
}

#[derive(Deserialize, Default)]
#[serde(default)]
struct WebhookPayload {
    action: String,
    installation: Option<InstallationPayload>,
    sender: SenderPayload,
    repository_selection: String,
    repositories_removed: Vec<RepositoryRefPayload>,
    repository: Option<RepositoryPayload>,
    pull_request: Option<PullRequestPayload>,
    check_run: Option<CheckRunPayload>,
    deployment: Option<DeploymentPayload>,
    deployment_status: Option<DeploymentStatusPayload>,
    release: Option<ReleasePayload>,
    issue: Option<IssuePayload>,
    comment: Option<CommentPayload>,
    sha: String,
    context: String,
    state: String,
    target_url: String,
}

#[derive(Deserialize, Default)]
#[serde(default)]
struct InstallationPayload {
    id: i64,
    suspended_at: Option<DateTime<Utc>>,
}

#[derive(Deserialize, Default)]
#[serde(default)]
struct SenderPayload {
    id: i64,
}

#[derive(Deserialize, Default)]
#[serde(default)]
struct RepositoryRefPayload {
    id: i64,
}

#[derive(Deserialize, Default)]
#[serde(default)]
struct RepositoryPayload {
    id: i64,
    full_name: String,
}

#[derive(Deserialize, Default)]
#[serde(default)]
struct PullRequestPayload {
    number: i64,
    title: String,
    state: String,
    draft: bool,
    merged: bool,
    merged_at: Option<DateTime<Utc>>,
    merge_commit_sha: String,
    html_url: String,
    head: PullRequestHeadPayload,
}

#[derive(Deserialize, Default)]
#[serde(default)]
struct PullRequestHeadPayload {
    sha: String,
    #[serde(rename = "ref")]
    reference: String,
}

#[derive(Deserialize, Default)]
#[serde(default)]
struct CheckRunPayload {
    id: i64,
    name: String,
    status: String,
    conclusion: String,
    head_sha: String,
    details_url: String,
    html_url: String,
}

#[derive(Deserialize, Default)]
#[serde(default)]
struct DeploymentPayload {
    id: i64,
    sha: String,
    #[serde(rename = "ref")]
    reference: String,
    environment: String,
    production_environment: bool,
    created_at: Option<DateTime<Utc>>,
}

#[derive(Deserialize, Default)]
#[serde(default)]
struct DeploymentStatusPayload {
    state: String,
    environment_url: String,
    target_url: String,
    log_url: String,
}

#[derive(Deserialize, Default)]
#[serde(default)]
struct ReleasePayload {
    id: i64,
    tag_name: String,
    html_url: String,
    draft: bool,
    prerelease: bool,
    published_at: Option<DateTime<Utc>>,
}

#[derive(Deserialize, Default)]
#[serde(default)]
struct IssuePayload {
    number: i64,
    pull_request: Option<IssuePullRequestPayload>,
}

#[derive(Deserialize, Default)]
#[serde(default)]
struct IssuePullRequestPayload {
    #[allow(dead_code)]
    url: String,
}

#[derive(Deserialize, Default)]
#[serde(default)]
struct CommentPayload {
    id: i64,
    body: String,
    updated_at: Option<DateTime<Utc>>,
    user: CommentUserPayload,
}

#[derive(Deserialize, Default)]
#[serde(default)]
struct CommentUserPayload {
    login: String,
    #[serde(rename = "type")]
    kind: String,
}

fn strip_nulls(value: &mut serde_json::Value) {
    match value {
        serde_json::Value::Object(map) => {
            map.retain(|_, item| !item.is_null());
            for item in map.values_mut() {
                strip_nulls(item);
            }
        }
        serde_json::Value::Array(items) => {
            for item in items {
                if item.is_null() {
                    *item = serde_json::Value::Object(Default::default());
                } else {
                    strip_nulls(item);
                }
            }
        }
        _ => {}
    }
}

fn parse_payload(body: &[u8]) -> Result<WebhookPayload, WebhookError> {
    let mut value: serde_json::Value =
        serde_json::from_slice(body).map_err(|_| WebhookError::Payload)?;
    if value.is_null() {
        value = serde_json::Value::Object(Default::default());
    }
    strip_nulls(&mut value);
    serde_json::from_value(value).map_err(|_| WebhookError::Payload)
}

fn truncate_second(value: NaiveDateTime) -> NaiveDateTime {
    value.with_nanosecond(0).unwrap_or(value)
}

fn now_second() -> NaiveDateTime {
    truncate_second(Utc::now().naive_utc())
}

impl Workspaces {
    pub async fn handle_github_webhook(
        &self,
        delivery_id: &str,
        event: &str,
        body: &[u8],
    ) -> Result<WebhookOutcome, WebhookError> {
        let payload = parse_payload(body)?;
        let received_at = now_second();
        let mut effect = WebhookEffect {
            delivery_id: delivery_id.to_owned(),
            event: event.to_owned(),
            received_at,
            ..Default::default()
        };
        if event == "github_app_authorization" {
            if payload.action == "revoked" && payload.sender.id > 0 {
                effect.revoke_github_user_id = payload.sender.id;
            }
            return self.apply_github_webhook(effect).await;
        }
        let Some(installation) = payload.installation.as_ref() else {
            return Ok(WebhookOutcome::Ignored);
        };
        if installation.id <= 0 {
            return Ok(WebhookOutcome::Ignored);
        }
        let Some(inst) = self
            .store
            .github_installation_by_installation_id(installation.id)
            .await?
        else {
            return Ok(WebhookOutcome::Ignored);
        };
        effect.business_id = inst.business_id;
        effect.installation_id = inst.installation_id;
        self.handle_github_event(event, &payload, &inst, &mut effect)
            .await?;
        self.apply_github_webhook(effect).await
    }

    async fn apply_github_webhook(
        &self,
        effect: WebhookEffect,
    ) -> Result<WebhookOutcome, WebhookError> {
        if self.store.apply_github_webhook(&effect).await? {
            return Ok(WebhookOutcome::Duplicate);
        }
        self.publish_linked_task_updates(&effect).await;
        Ok(WebhookOutcome::Processed)
    }

    async fn publish_linked_task_updates(&self, effect: &WebhookEffect) {
        if !effect.has_changes() {
            return;
        }
        let Ok(tasks) = self.store.tasks_linked_to_github_change(effect).await else {
            return;
        };
        for task in tasks {
            self.backplane
                .publish_as(&format!("task:{}", task.id), "task.updated", task.id, 0)
                .await;
            if task.project_id == 0 {
                continue;
            }
            self.backplane
                .publish_as(
                    &format!("project:{}", task.project_id),
                    "task.updated",
                    task.id,
                    0,
                )
                .await;
        }
    }

    async fn handle_github_event(
        &self,
        event: &str,
        payload: &WebhookPayload,
        inst: &WebhookInstallation,
        effect: &mut WebhookEffect,
    ) -> Result<(), WebhookError> {
        match event {
            "installation" => handle_installation(payload, effect),
            "installation_repositories" => {
                self.handle_installation_repositories(payload, inst, effect)
                    .await?
            }
            "pull_request" => handle_pull_request(payload, effect),
            "check_run" => handle_check_run(payload, effect),
            "status" => handle_status(payload, effect),
            "deployment" | "deployment_status" => {
                self.handle_deployment(payload, inst, effect).await?
            }
            "issue_comment" => self.handle_issue_comment(payload, inst, effect).await?,
            "release" => self.handle_release(payload, inst, effect).await?,
            _ => {}
        }
        Ok(())
    }

    async fn handle_installation_repositories(
        &self,
        payload: &WebhookPayload,
        inst: &WebhookInstallation,
        effect: &mut WebhookEffect,
    ) -> Result<(), WebhookError> {
        let removed = payload
            .repositories_removed
            .iter()
            .filter(|repo| repo.id > 0)
            .map(|repo| repo.id)
            .collect::<Vec<_>>();
        if !removed.is_empty() || payload.repository_selection != "selected" {
            effect.remove_repository_ids.extend(removed);
            return Ok(());
        }
        effect.remove_repository_ids = self
            .github_picked_repositories_outside_installation(inst)
            .await?;
        Ok(())
    }

    async fn github_picked_repositories_outside_installation(
        &self,
        inst: &WebhookInstallation,
    ) -> Result<Vec<i64>, WebhookError> {
        let picked = self
            .store
            .list_installation_project_repository_ids(inst.business_id, inst.installation_id)
            .await?;
        if picked.is_empty() {
            return Ok(Vec::new());
        }
        let Some(client) = self.github.as_ref() else {
            return Ok(Vec::new());
        };
        let available = match client
            .list_installation_repositories(inst.installation_id)
            .await
        {
            Ok(available) => available,
            Err(error) => {
                eprintln!("Flow GitHub repository listing failed: {error:?}");
                return Err(WebhookError::Processing);
            }
        };
        if available.len() >= GITHUB_REPOSITORY_LIST_CAP {
            return Ok(Vec::new());
        }
        let reachable = available
            .into_iter()
            .map(|repo| repo.id)
            .collect::<HashSet<_>>();
        Ok(picked
            .into_iter()
            .filter(|id| !reachable.contains(id))
            .collect())
    }

    async fn handle_deployment(
        &self,
        payload: &WebhookPayload,
        inst: &WebhookInstallation,
        effect: &mut WebhookEffect,
    ) -> Result<(), WebhookError> {
        let Some(deployment) = payload.deployment.as_ref() else {
            return Ok(());
        };
        let Some(repository) = payload.repository.as_ref().filter(|repo| repo.id > 0) else {
            return Ok(());
        };
        if deployment.id <= 0 {
            return Ok(());
        }
        let production =
            is_production_environment(&deployment.environment, deployment.production_environment);
        let releases_on = production
            && self
                .store
                .feature_flag_enabled(RELEASES_FLAG, inst.business_id)
                .await;
        if !releases_on
            && !self
                .store
                .feature_flag_enabled(PREVIEWS_FLAG, inst.business_id)
                .await
        {
            return Ok(());
        }
        let mut update = DeploymentUpdate {
            repository_id: repository.id,
            external_id: format!("deployment:{}", deployment.id),
            source: DEPLOYMENT_SOURCE_GITHUB.to_owned(),
            sha: deployment.sha.clone(),
            reference: truncate_chars(&deployment.reference, 255),
            pr_number: 0,
            environment: truncate_chars(&deployment.environment, 255),
            production,
            state: String::new(),
            url: String::new(),
            log_url: String::new(),
            source_updated_at: None,
        };
        if let Some(status) = payload.deployment_status.as_ref() {
            let state = deployment_state(&status.state);
            if state.is_empty() {
                return Ok(());
            }
            update.state = state.to_owned();
            update.url = web_url(&status.environment_url).unwrap_or_default();
            update.log_url = web_url(&status.log_url).unwrap_or_default();
            if update.log_url.is_empty() {
                update.log_url = web_url(&status.target_url).unwrap_or_default();
            }
            if update.url.is_empty() && update.state == DEPLOYMENT_READY {
                update.url = web_url(&status.target_url).unwrap_or_default();
            }
        } else if payload.action == "created" {
            update.state = DEPLOYMENT_BUILDING.to_owned();
        }
        let release_base =
            if releases_on && update.state == DEPLOYMENT_READY && !deployment.sha.is_empty() {
                Some((
                    repository.id,
                    update.external_id.clone(),
                    update.environment.clone(),
                    update.url.clone(),
                ))
            } else {
                None
            };
        effect.deployments.push(update);
        let Some((repository_id, external_id, environment, url)) = release_base else {
            return Ok(());
        };
        let started = deployment
            .created_at
            .as_ref()
            .map(|at| at.naive_utc())
            .unwrap_or(effect.received_at);
        let pr_numbers = self
            .pull_requests_shipped_by(
                inst,
                repository_id,
                &repository.full_name,
                &deployment.sha,
                started,
            )
            .await?;
        let version = truncate_chars(
            &release_version_from_deployment(
                &deployment.reference,
                &deployment.sha,
                effect.received_at,
            ),
            MAX_RELEASE_VERSION_LENGTH,
        );
        effect.releases.push(ReleaseUpdate {
            repository_id,
            external_id,
            source: RELEASE_SOURCE_DEPLOYMENT.to_owned(),
            version,
            environment,
            url: web_url_within(&url, MAX_RELEASE_URL_LENGTH).unwrap_or_default(),
            released_at: effect.received_at,
            pr_numbers,
        });
        Ok(())
    }

    async fn handle_release(
        &self,
        payload: &WebhookPayload,
        inst: &WebhookInstallation,
        effect: &mut WebhookEffect,
    ) -> Result<(), WebhookError> {
        let Some(release) = payload.release.as_ref() else {
            return Ok(());
        };
        let Some(repository) = payload.repository.as_ref().filter(|repo| repo.id > 0) else {
            return Ok(());
        };
        if release.id <= 0
            || release.draft
            || release.prerelease
            || release.tag_name.is_empty()
            || !matches!(payload.action.as_str(), "published" | "released")
        {
            return Ok(());
        }
        if !self
            .store
            .feature_flag_enabled(RELEASES_FLAG, inst.business_id)
            .await
        {
            return Ok(());
        }
        let released_at = release
            .published_at
            .as_ref()
            .map(|at| at.naive_utc())
            .unwrap_or(effect.received_at);
        let pr_numbers = self
            .pull_requests_shipped_by(
                inst,
                repository.id,
                &repository.full_name,
                &release.tag_name,
                released_at,
            )
            .await?;
        effect.releases.push(ReleaseUpdate {
            repository_id: repository.id,
            external_id: format!("release:{}", release.id),
            source: RELEASE_SOURCE_TAG.to_owned(),
            version: truncate_chars(&release.tag_name, MAX_RELEASE_VERSION_LENGTH),
            environment: String::new(),
            url: web_url_within(&release.html_url, MAX_RELEASE_URL_LENGTH).unwrap_or_default(),
            released_at,
            pr_numbers,
        });
        Ok(())
    }

    async fn handle_issue_comment(
        &self,
        payload: &WebhookPayload,
        inst: &WebhookInstallation,
        effect: &mut WebhookEffect,
    ) -> Result<(), WebhookError> {
        let Some(comment) = payload.comment.as_ref() else {
            return Ok(());
        };
        let Some(issue) = payload.issue.as_ref() else {
            return Ok(());
        };
        let Some(repository) = payload.repository.as_ref().filter(|repo| repo.id > 0) else {
            return Ok(());
        };
        if comment.id <= 0
            || issue.pull_request.is_none()
            || issue.number <= 0
            || comment.user.kind != "Bot"
            || !is_preview_bot(&comment.user.login)
        {
            return Ok(());
        }
        if !self
            .store
            .feature_flag_enabled(PREVIEWS_FLAG, inst.business_id)
            .await
        {
            return Ok(());
        }
        match payload.action.as_str() {
            "deleted" => {
                effect.deleted_comments.push(CommentDeletion {
                    repository_id: repository.id,
                    comment_id: comment.id,
                    pr_number: issue.number,
                });
                return Ok(());
            }
            "created" | "edited" => {}
            _ => return Ok(()),
        }
        let edited = comment
            .updated_at
            .as_ref()
            .map(|at| truncate_second(at.naive_utc()))
            .unwrap_or(effect.received_at);
        for link in parse_preview_comment(&comment.user.login, &comment.body) {
            effect.deployments.push(DeploymentUpdate {
                repository_id: repository.id,
                external_id: truncate_chars(&format!("comment:{}:{}", comment.id, link.host), 191),
                source: DEPLOYMENT_SOURCE_BOT.to_owned(),
                sha: String::new(),
                reference: String::new(),
                pr_number: issue.number,
                environment: link.environment,
                production: false,
                state: link.state,
                url: link.url,
                log_url: String::new(),
                source_updated_at: Some(edited),
            });
        }
        Ok(())
    }

    async fn pull_requests_shipped_by(
        &self,
        inst: &WebhookInstallation,
        repository_id: i64,
        repo_full_name: &str,
        head: &str,
        started_at: NaiveDateTime,
    ) -> Result<Vec<i64>, WebhookError> {
        let candidates = self
            .store
            .unreleased_merged_pull_requests(
                inst.business_id,
                repository_id,
                started_at,
                MAX_RELEASE_CANDIDATES,
            )
            .await?;
        let Some(client) = self.github.as_ref().filter(|_| !repo_full_name.is_empty()) else {
            return Ok(candidates.into_iter().map(|pr| pr.number).collect());
        };
        let deadline = Instant::now() + RELEASE_CHECK_BUDGET;
        let token = match tokio::time::timeout_at(
            deadline,
            client.installation_token(inst.installation_id),
        )
        .await
        {
            Ok(Ok(token)) => token,
            Ok(Err(error)) => {
                eprintln!("Flow GitHub token for release checks failed: {error:?}");
                return Ok(Vec::new());
            }
            Err(_) => {
                eprintln!("Flow GitHub token for release checks timed out");
                return Ok(Vec::new());
            }
        };
        let token = token.as_str();
        Ok(shipped_within(
            &candidates,
            RELEASE_CHECK_CONCURRENCY,
            deadline,
            |pr| async move {
                match client
                    .commit_contains(token, repo_full_name, &pr.merge_commit_sha, head)
                    .await
                {
                    Ok(contains) => contains,
                    Err(error) => {
                        eprintln!("Flow GitHub compare failed for PR {}: {error:?}", pr.number);
                        false
                    }
                }
            },
        )
        .await)
    }
}

/// Asks `contains` about each pull request with a merge commit, `concurrency`
/// at a time, and returns, in their order, the ones it confirmed before
/// `deadline`. A pull request it could not confirm in time waits for the next
/// deploy rather than being released wrongly.
async fn shipped_within<'a, F, Fut>(
    candidates: &'a [MergedPullRequest],
    concurrency: usize,
    deadline: Instant,
    contains: F,
) -> Vec<i64>
where
    F: Fn(&'a MergedPullRequest) -> Fut,
    Fut: Future<Output = bool>,
{
    let checks: Vec<_> = candidates
        .iter()
        .enumerate()
        .filter(|(_, pr)| !pr.merge_commit_sha.is_empty())
        .map(|(index, pr)| {
            let check = contains(pr);
            async move { (index, check.await) }
        })
        .collect();
    let mut checks = futures_util::stream::iter(checks).buffer_unordered(concurrency);
    let mut confirmed = Vec::new();
    loop {
        match tokio::time::timeout_at(deadline, checks.next()).await {
            Ok(Some((index, true))) => confirmed.push(index),
            Ok(Some((_, false))) => {}
            Ok(None) => break,
            Err(_) => {
                eprintln!(
                    "Flow GitHub release checks ran out of time; the rest wait for the next deploy"
                );
                break;
            }
        }
    }
    confirmed.sort_unstable();
    confirmed
        .into_iter()
        .map(|index| candidates[index].number)
        .collect()
}

fn handle_installation(payload: &WebhookPayload, effect: &mut WebhookEffect) {
    match payload.action.as_str() {
        "deleted" => effect.delete_installation = true,
        "suspend" => {
            let at = payload
                .installation
                .as_ref()
                .and_then(|installation| installation.suspended_at.as_ref())
                .map(|at| at.naive_utc())
                .unwrap_or(effect.received_at);
            effect.set_suspended = true;
            effect.suspended_at = Some(at);
        }
        "unsuspend" => {
            effect.set_suspended = true;
            effect.suspended_at = None;
        }
        _ => {}
    }
}

fn handle_pull_request(payload: &WebhookPayload, effect: &mut WebhookEffect) {
    let Some(pr) = payload.pull_request.as_ref() else {
        return;
    };
    let Some(repository) = payload.repository.as_ref().filter(|repo| repo.id > 0) else {
        return;
    };
    if pr.number <= 0 {
        return;
    }
    let mut update = PullRequestUpdate {
        repository_id: repository.id,
        repo_full_name: repository.full_name.clone(),
        number: pr.number,
        title: truncate_chars(&pr.title, 500),
        state: github_pr_state(&pr.state, pr.draft, pr.merged).to_owned(),
        head_sha: pr.head.sha.clone(),
        head_ref: truncate_chars(&pr.head.reference, 255),
        html_url: pr.html_url.clone(),
        merged_at: None,
        merge_commit_sha: String::new(),
    };
    if pr.merged {
        update.merged_at = pr.merged_at.as_ref().map(|at| at.naive_utc());
        update.merge_commit_sha = pr.merge_commit_sha.clone();
    }
    effect.pull_requests.push(update);
}

fn handle_check_run(payload: &WebhookPayload, effect: &mut WebhookEffect) {
    let Some(run) = payload.check_run.as_ref() else {
        return;
    };
    let Some(repository) = payload.repository.as_ref().filter(|repo| repo.id > 0) else {
        return;
    };
    if run.id <= 0 || run.head_sha.is_empty() {
        return;
    }
    let details = if run.details_url.is_empty() {
        &run.html_url
    } else {
        &run.details_url
    };
    effect.checks.push(CheckUpdate {
        repository_id: repository.id,
        head_sha: run.head_sha.clone(),
        external_id: format!("run:{}", run.id),
        name: truncate_chars(&run.name, 255),
        status: run.status.clone(),
        conclusion: run.conclusion.clone(),
        details_url: web_url_within(details, MAX_CHECK_URL_LENGTH).unwrap_or_default(),
    });
}

fn handle_status(payload: &WebhookPayload, effect: &mut WebhookEffect) {
    let Some(repository) = payload.repository.as_ref().filter(|repo| repo.id > 0) else {
        return;
    };
    if payload.sha.is_empty() || payload.context.is_empty() {
        return;
    }
    let mut status = "completed";
    let mut conclusion = "";
    match payload.state.as_str() {
        "pending" => status = "in_progress",
        "success" => conclusion = "success",
        "failure" | "error" => conclusion = "failure",
        _ => return,
    }
    effect.checks.push(CheckUpdate {
        repository_id: repository.id,
        head_sha: payload.sha.clone(),
        external_id: truncate_chars(&format!("status:{}", payload.context), 191),
        name: truncate_chars(&payload.context, 255),
        status: status.to_owned(),
        conclusion: conclusion.to_owned(),
        details_url: web_url_within(&payload.target_url, MAX_CHECK_URL_LENGTH).unwrap_or_default(),
    });
}

#[cfg(test)]
mod tests {
    use super::*;
    use chrono::NaiveDate;

    fn merged(count: i64) -> Vec<MergedPullRequest> {
        (1..=count)
            .map(|number| MergedPullRequest {
                number,
                merge_commit_sha: format!("m{number}"),
            })
            .collect()
    }

    // GitHub drops a delivery after 10 seconds, so a first deploy with many
    // merged pull requests must not check them one after the other.
    #[tokio::test]
    async fn checks_a_first_deploy_side_by_side_within_githubs_time_limit() {
        let candidates = merged(MAX_RELEASE_CANDIDATES);
        let started = Instant::now();
        let shipped = shipped_within(
            &candidates,
            RELEASE_CHECK_CONCURRENCY,
            started + RELEASE_CHECK_BUDGET,
            |_| async {
                tokio::time::sleep(Duration::from_millis(300)).await;
                true
            },
        )
        .await;
        let took = started.elapsed();
        // One after the other, these 50 checks take 15 seconds.
        assert!(took < Duration::from_secs(3), "took {took:?}");
        assert_eq!(shipped, (1..=MAX_RELEASE_CANDIDATES).collect::<Vec<_>>());
    }

    // A slow GitHub costs the delivery no more than the budget. What was not
    // confirmed in time is left for the next deploy, never released wrongly.
    #[tokio::test]
    async fn stops_waiting_for_a_slow_github_and_leaves_the_rest_for_later() {
        let mut candidates = merged(4);
        candidates[2].merge_commit_sha.clear();
        let started = Instant::now();
        let shipped = shipped_within(
            &candidates,
            2,
            started + Duration::from_millis(500),
            |pr| async move {
                if pr.number == 2 {
                    tokio::time::sleep(Duration::from_secs(30)).await;
                }
                pr.number != 4
            },
        )
        .await;
        let took = started.elapsed();
        assert!(took < Duration::from_secs(2), "took {took:?}");
        assert_eq!(shipped, vec![1]);
    }

    #[test]
    fn release_checks_answer_before_github_gives_up() {
        assert!(RELEASE_CHECK_BUDGET < Duration::from_secs(10));
    }

    #[test]
    fn parses_null_scalars_like_go_unmarshal() {
        let payload = parse_payload(
            br#"{"action":"opened","installation":{"id":12,"suspended_at":null},"sender":null,
"repository":{"id":501,"full_name":"acme/web"},
"pull_request":{"number":7,"title":"Login","state":"open","draft":false,"merged":false,
"merged_at":null,"merge_commit_sha":null,"html_url":"https://github.com/acme/web/pull/7",
"head":{"sha":"abc","ref":null}},
"check_run":{"id":11,"name":"build","status":"in_progress","conclusion":null,"head_sha":"abc","details_url":"","html_url":"https://ci.example/11"}}"#,
        )
        .expect("payload");
        let mut effect = WebhookEffect::default();
        handle_pull_request(&payload, &mut effect);
        assert_eq!(effect.pull_requests.len(), 1);
        let pr = &effect.pull_requests[0];
        assert_eq!((pr.state.as_str(), pr.head_ref.as_str()), ("open", ""));
        assert!(pr.merged_at.is_none() && pr.merge_commit_sha.is_empty());
        handle_check_run(&payload, &mut effect);
        assert_eq!(effect.checks.len(), 1);
        let check = &effect.checks[0];
        assert_eq!(
            (
                check.external_id.as_str(),
                check.conclusion.as_str(),
                check.details_url.as_str()
            ),
            ("run:11", "", "https://ci.example/11")
        );
        assert!(matches!(
            parse_payload(br#"{"action":"#),
            Err(WebhookError::Payload)
        ));
        assert!(parse_payload(b"null").is_ok());
    }

    #[test]
    fn installation_pull_request_and_status_effects() {
        let suspend = parse_payload(
            br#"{"action":"suspend","installation":{"id":9001,"suspended_at":"2026-11-17T10:00:00Z"}}"#,
        )
        .unwrap();
        let mut effect = WebhookEffect::default();
        effect.received_at = NaiveDate::from_ymd_opt(2026, 11, 17)
            .and_then(|d| d.and_hms_opt(12, 0, 0))
            .unwrap();
        handle_installation(&suspend, &mut effect);
        assert!(effect.set_suspended);
        assert_eq!(
            effect.suspended_at.unwrap().format("%H:%M").to_string(),
            "10:00"
        );
        let unsuspend =
            parse_payload(br#"{"action":"unsuspend","installation":{"id":9001}}"#).unwrap();
        handle_installation(&unsuspend, &mut effect);
        assert!(effect.set_suspended && effect.suspended_at.is_none());
        let deleted = parse_payload(br#"{"action":"deleted","installation":{"id":9001}}"#).unwrap();
        handle_installation(&deleted, &mut effect);
        assert!(effect.delete_installation);

        let merged = parse_payload(
            br#"{"action":"closed","repository":{"id":501,"full_name":"acme/web"},
"pull_request":{"number":7,"title":"Login","state":"closed","draft":false,"merged":true,
"merged_at":"2026-12-01T10:00:00Z","merge_commit_sha":"m7","html_url":"https://github.com/acme/web/pull/7",
"head":{"sha":"def","ref":"fix/7"}}}"#,
        )
        .unwrap();
        let mut code_effect = WebhookEffect::default();
        handle_pull_request(&merged, &mut code_effect);
        let pr = &code_effect.pull_requests[0];
        assert_eq!(
            (pr.state.as_str(), pr.merge_commit_sha.as_str()),
            ("merged", "m7")
        );
        assert!(pr.merged_at.is_some());

        let status = parse_payload(
            br#"{"repository":{"id":501,"full_name":"acme/web"},"sha":"abc","context":"ci/lint","state":"success","target_url":"https://lint.example"}"#,
        )
        .unwrap();
        handle_status(&status, &mut code_effect);
        let check = &code_effect.checks[0];
        assert_eq!(
            (
                check.external_id.as_str(),
                check.status.as_str(),
                check.conclusion.as_str(),
                check.details_url.as_str()
            ),
            (
                "status:ci/lint",
                "completed",
                "success",
                "https://lint.example"
            )
        );
        let pending = parse_payload(
            br#"{"repository":{"id":501},"sha":"abc","context":"ci/lint","state":"pending"}"#,
        )
        .unwrap();
        handle_status(&pending, &mut code_effect);
        assert_eq!(code_effect.checks[1].status, "in_progress");
        let unknown = parse_payload(
            br#"{"repository":{"id":501},"sha":"abc","context":"ci/lint","state":"weird"}"#,
        )
        .unwrap();
        handle_status(&unknown, &mut code_effect);
        assert_eq!(code_effect.checks.len(), 2);
    }
}
