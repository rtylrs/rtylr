use chrono::NaiveDateTime;
use regex::Regex;
use std::collections::HashSet;
use std::sync::LazyLock;

pub const DEPLOYMENT_BUILDING: &str = "building";
pub const DEPLOYMENT_READY: &str = "ready";
pub const DEPLOYMENT_FAILED: &str = "failed";
pub const DEPLOYMENT_INACTIVE: &str = "inactive";
pub const DEPLOYMENT_SOURCE_GITHUB: &str = "deployment";
pub const DEPLOYMENT_SOURCE_BOT: &str = "comment";
pub const RELEASE_SOURCE_DEPLOYMENT: &str = "deployment";
pub const RELEASE_SOURCE_TAG: &str = "release";
/// Matches flow_github_checks.details_url.
pub const MAX_CHECK_URL_LENGTH: usize = 500;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum WebhookOutcome {
    Processed,
    Duplicate,
    Ignored,
}

#[derive(Debug, Clone)]
pub struct WebhookInstallation {
    pub business_id: i64,
    pub installation_id: i64,
}

#[derive(Debug, Clone)]
pub struct MergedPullRequest {
    pub number: i64,
    pub merge_commit_sha: String,
}

#[derive(Debug, Clone)]
pub struct ChangedTask {
    pub id: i64,
    pub project_id: i64,
}

#[derive(Debug, Clone, Default)]
pub struct PullRequestUpdate {
    pub repository_id: i64,
    pub repo_full_name: String,
    pub number: i64,
    pub title: String,
    pub state: String,
    pub head_sha: String,
    pub head_ref: String,
    pub html_url: String,
    pub merged_at: Option<NaiveDateTime>,
    pub merge_commit_sha: String,
}

#[derive(Debug, Clone, Default)]
pub struct CheckUpdate {
    pub repository_id: i64,
    pub head_sha: String,
    pub external_id: String,
    pub name: String,
    pub status: String,
    pub conclusion: String,
    pub details_url: String,
}

#[derive(Debug, Clone, Default)]
pub struct DeploymentUpdate {
    pub repository_id: i64,
    pub external_id: String,
    pub source: String,
    pub sha: String,
    pub reference: String,
    pub pr_number: i64,
    pub environment: String,
    pub production: bool,
    pub state: String,
    pub url: String,
    pub log_url: String,
    pub source_updated_at: Option<NaiveDateTime>,
}

#[derive(Debug, Clone, Default)]
pub struct CommentDeletion {
    pub repository_id: i64,
    pub comment_id: i64,
    pub pr_number: i64,
}

#[derive(Debug, Clone, Default)]
pub struct ReleaseUpdate {
    pub repository_id: i64,
    pub external_id: String,
    pub source: String,
    pub version: String,
    pub environment: String,
    pub url: String,
    pub released_at: NaiveDateTime,
    pub pr_numbers: Vec<i64>,
}

#[derive(Debug, Clone, Default)]
pub struct WebhookEffect {
    pub delivery_id: String,
    pub event: String,
    pub business_id: i64,
    pub installation_id: i64,
    pub received_at: NaiveDateTime,
    pub delete_installation: bool,
    pub set_suspended: bool,
    pub suspended_at: Option<NaiveDateTime>,
    pub remove_repository_ids: Vec<i64>,
    pub revoke_github_user_id: i64,
    pub pull_requests: Vec<PullRequestUpdate>,
    pub checks: Vec<CheckUpdate>,
    pub deployments: Vec<DeploymentUpdate>,
    pub deleted_comments: Vec<CommentDeletion>,
    pub releases: Vec<ReleaseUpdate>,
}

impl WebhookEffect {
    pub fn has_changes(&self) -> bool {
        !self.pull_requests.is_empty()
            || !self.checks.is_empty()
            || !self.deployments.is_empty()
            || !self.deleted_comments.is_empty()
            || !self.releases.is_empty()
    }
}

pub fn truncate_chars(value: &str, max: usize) -> String {
    if value.chars().count() <= max {
        return value.to_owned();
    }
    value.chars().take(max).collect()
}

pub fn github_pr_state(state: &str, draft: bool, merged: bool) -> &'static str {
    if merged {
        "merged"
    } else if state == "closed" {
        "closed"
    } else if draft {
        "draft"
    } else {
        "open"
    }
}

pub fn deployment_state(state: &str) -> &'static str {
    match state {
        "queued" | "pending" | "in_progress" => DEPLOYMENT_BUILDING,
        "success" => DEPLOYMENT_READY,
        "failure" | "error" => DEPLOYMENT_FAILED,
        "inactive" => DEPLOYMENT_INACTIVE,
        _ => "",
    }
}

pub fn is_production_environment(name: &str, flagged: bool) -> bool {
    flagged
        || matches!(
            name.trim().to_ascii_lowercase().as_str(),
            "production" | "prod" | "live"
        )
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PreviewLink {
    pub environment: String,
    pub url: String,
    pub host: String,
    pub state: String,
}

struct PreviewBot {
    name: &'static str,
    host: &'static str,
    paths: &'static [&'static str],
}

fn preview_bot(login: &str) -> Option<PreviewBot> {
    match login {
        "vercel[bot]" => Some(PreviewBot {
            name: "Vercel",
            host: "vercel.app",
            paths: &[],
        }),
        "netlify[bot]" => Some(PreviewBot {
            name: "Netlify",
            host: "netlify.app",
            paths: &[],
        }),
        "cloudflare-workers-and-pages[bot]" => Some(PreviewBot {
            name: "Cloudflare Pages",
            host: "pages.dev",
            paths: &[],
        }),
        "expo[bot]" => Some(PreviewBot {
            name: "Expo",
            host: "expo.dev",
            paths: &["/builds/", "/preview/"],
        }),
        _ => None,
    }
}

pub fn is_preview_bot(login: &str) -> bool {
    preview_bot(login).is_some()
}

static COMMENT_URL: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r#"https?://[^\t\n\f\r <>()\[\]"'|*`]+"#).expect("comment URL regex")
});
static WORD_SPLIT: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"[^\p{L}\p{N}]+").expect("word regex"));

pub fn parse_preview_comment(login: &str, body: &str) -> Vec<PreviewLink> {
    let Some(bot) = preview_bot(login) else {
        return Vec::new();
    };
    let overall = comment_state(body);
    let mut links = Vec::new();
    let mut seen = HashSet::new();
    for line in body.split('\n') {
        for matched in COMMENT_URL.find_iter(line) {
            let raw = matched.as_str().trim_end_matches(['.', ',', ';', ':', '!']);
            let Some(normalized) = crate::domain::links::web_url(raw) else {
                continue;
            };
            let Ok(parsed) = url::Url::parse(&normalized) else {
                continue;
            };
            let Some(host) = parsed.host_str() else {
                continue;
            };
            let host = host.to_ascii_lowercase();
            if !on_host(&host, bot.host) || !has_any_path(parsed.path(), bot.paths) {
                continue;
            }
            if !seen.insert(host.clone()) {
                continue;
            }
            let state = line_state(line);
            let state = if state.is_empty() { overall } else { state };
            links.push(PreviewLink {
                environment: bot.name.to_owned(),
                url: normalized,
                host,
                state: state.to_owned(),
            });
        }
    }
    links
}

fn on_host(host: &str, domain: &str) -> bool {
    host == domain || host.ends_with(&format!(".{domain}"))
}

fn has_any_path(path: &str, wanted: &[&str]) -> bool {
    wanted.is_empty() || wanted.iter().any(|item| path.contains(item))
}

fn line_state(line: &str) -> &'static str {
    let text = COMMENT_URL.replace_all(line, " ").to_lowercase();
    let mut failed = text.contains('❌');
    let mut building = text.contains('⏳') || text.contains('🔄');
    let mut ready = text.contains('✅');
    for word in WORD_SPLIT.split(&text) {
        failed |= matches!(
            word,
            "failed" | "failure" | "error" | "errored" | "canceled" | "cancelled"
        );
        building |= matches!(word, "building" | "processing" | "queued" | "pending");
        ready |= matches!(word, "ready" | "successful" | "success" | "deployed");
    }
    if text.contains("in progress") {
        building = true;
    }
    if failed {
        DEPLOYMENT_FAILED
    } else if building {
        DEPLOYMENT_BUILDING
    } else if ready {
        DEPLOYMENT_READY
    } else {
        ""
    }
}

fn comment_state(body: &str) -> &'static str {
    let state = line_state(&body.replace('\n', " "));
    if state.is_empty() {
        DEPLOYMENT_READY
    } else {
        state
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::domain::links::web_url;
    use crate::domain::releases::release_version_from_deployment;
    use chrono::NaiveDate;

    #[test]
    fn parses_preview_comments_per_bot_and_host() {
        struct Case<'a> {
            login: &'a str,
            body: &'a str,
            want: Vec<(&'a str, &'a str, &'a str)>,
        }
        let cases = [
            Case {
                login: "vercel[bot]",
                body: "| Name | Status | Preview |\n| :--- | :----- | :------ |\n| **web** | ✅ Ready ([Inspect](https://vercel.com/acme/web/AbC)) | [Visit Preview](https://web-git-fix-login-acme.vercel.app) |\n| **docs** | 🔄 Building ([Inspect](https://vercel.com/acme/docs/x)) | [Visit Preview](https://docs-git-fix-login-acme.vercel.app) |",
                want: vec![
                    ("Vercel", "https://web-git-fix-login-acme.vercel.app", DEPLOYMENT_READY),
                    ("Vercel", "https://docs-git-fix-login-acme.vercel.app", DEPLOYMENT_BUILDING),
                ],
            },
            Case {
                login: "vercel[bot]",
                body: "| **web** | ✅ Ready | [Visit Preview](https://web-git-fix-error-toast-acme.vercel.app) |",
                want: vec![("Vercel", "https://web-git-fix-error-toast-acme.vercel.app", DEPLOYMENT_READY)],
            },
            Case {
                login: "netlify[bot]",
                body: "### ❌ Deploy Preview for *acme* failed.\n| 🔨 Latest deploy log | https://app.netlify.com/sites/acme/deploys/1 |\n| 😎 Deploy Preview | https://deploy-preview-7--acme.netlify.app |",
                want: vec![("Netlify", "https://deploy-preview-7--acme.netlify.app", DEPLOYMENT_FAILED)],
            },
            Case {
                login: "netlify[bot]",
                body: "### ✅ Deploy Preview for *acme* ready!\n| 🔨 Latest commit | abc |\n| 😎 Deploy Preview | https://deploy-preview-7--acme.netlify.app |",
                want: vec![("Netlify", "https://deploy-preview-7--acme.netlify.app", DEPLOYMENT_READY)],
            },
            Case {
                login: "cloudflare-workers-and-pages[bot]",
                body: "## Deploying with Cloudflare Pages\n<tr><td>Status:</td><td>✅ Deploy successful!</td></tr>\n<tr><td>Preview URL:</td><td><a href='https://1a2b.acme.pages.dev'>https://1a2b.acme.pages.dev</a></td></tr>",
                want: vec![("Cloudflare Pages", "https://1a2b.acme.pages.dev", DEPLOYMENT_READY)],
            },
            Case {
                login: "expo[bot]",
                body: "Build ready: https://expo.dev/accounts/acme/projects/app/builds/42 (docs: https://expo.dev/docs)",
                want: vec![("Expo", "https://expo.dev/accounts/acme/projects/app/builds/42", DEPLOYMENT_READY)],
            },
            Case {
                login: "expo[bot]",
                body: "Preview https://notexpo.dev/x/builds/1 and https://expo.dev.evil.example/builds/2",
                want: vec![],
            },
            Case {
                login: "vercel[bot]",
                body: "Preview https://xn--vercl-0ra.app/x",
                want: vec![],
            },
            Case {
                login: "vercel[bot]",
                body: "Visit https://web-abc.vercel.app@evil.example/login",
                want: vec![],
            },
            Case {
                login: "vercel[bot]",
                body: "Preview: https://deploy-preview-7--acme.netlify.app",
                want: vec![],
            },
            Case {
                login: "github-actions[bot]",
                body: "Preview: https://web-abc.vercel.app",
                want: vec![],
            },
        ];
        for case in cases {
            let got = parse_preview_comment(case.login, case.body);
            assert_eq!(got.len(), case.want.len());
            for (link, (environment, url, state)) in got.iter().zip(case.want) {
                assert_eq!(link.environment.as_str(), environment);
                assert_eq!(link.url.as_str(), url);
                assert_eq!(link.state.as_str(), state);
            }
        }
    }

    #[test]
    fn web_url_accepts_safe_absolute_urls() {
        let long = format!("https://{}", "a".repeat(2050));
        for (raw, ok) in [
            ("https://web-abc.vercel.app", true),
            ("http://localhost:3000/x", true),
            ("javascript:alert(1)", false),
            ("https://web.vercel.app@evil.example/login", false),
            ("ftp://files.example", false),
            (long.as_str(), false),
        ] {
            assert_eq!(web_url(raw).is_some(), ok, "{raw}");
        }
    }

    #[test]
    fn a_link_that_does_not_fit_its_column_is_left_out() {
        use crate::domain::links::web_url_within;
        use crate::domain::releases::MAX_RELEASE_URL_LENGTH;
        let base = "https://acme.example/";
        let fits = format!("{base}{}", "a".repeat(MAX_RELEASE_URL_LENGTH - base.len()));
        let too_long = format!("{fits}a");
        assert_eq!(
            web_url_within(&fits, MAX_RELEASE_URL_LENGTH).as_deref(),
            Some(fits.as_str())
        );
        assert_eq!(web_url_within(&too_long, MAX_RELEASE_URL_LENGTH), None);
        assert_eq!(web_url_within(&too_long, MAX_CHECK_URL_LENGTH), None);
        assert_eq!(
            web_url_within("javascript:alert(1)", MAX_CHECK_URL_LENGTH),
            None
        );
        let wide = format!("{base}{}", "é".repeat(MAX_RELEASE_URL_LENGTH));
        assert_eq!(web_url_within(&wide, MAX_RELEASE_URL_LENGTH), None);
    }

    #[test]
    fn deployment_state_and_production_environment() {
        for (input, want) in [
            ("queued", DEPLOYMENT_BUILDING),
            ("in_progress", DEPLOYMENT_BUILDING),
            ("success", DEPLOYMENT_READY),
            ("error", DEPLOYMENT_FAILED),
            ("failure", DEPLOYMENT_FAILED),
            ("inactive", DEPLOYMENT_INACTIVE),
            ("weird", ""),
        ] {
            assert_eq!(deployment_state(input), want, "{input}");
        }
        assert!(is_production_environment("Production", false));
        assert!(is_production_environment("eu-main", true));
        assert!(!is_production_environment("Preview", false));
    }

    #[test]
    fn release_version_names_from_deployments() {
        let at = NaiveDate::from_ymd_opt(2026, 11, 30)
            .and_then(|d| d.and_hms_opt(10, 0, 0))
            .unwrap();
        for (reference, sha, want) in [
            ("v1.4", "abcdef123", "v1.4"),
            ("refs/tags/2.0.1", "abcdef123", "2.0.1"),
            ("main", "abcdef123", "abcdef1"),
            ("main", "", "2026-11-30"),
        ] {
            assert_eq!(
                release_version_from_deployment(reference, sha, at),
                want,
                "{reference} {sha}"
            );
        }
        assert_eq!(github_pr_state("closed", false, true), "merged");
        assert_eq!(github_pr_state("closed", false, false), "closed");
        assert_eq!(github_pr_state("open", true, false), "draft");
        assert_eq!(github_pr_state("open", false, false), "open");
        assert_eq!(truncate_chars("héllo", 2), "hé");
    }
}
