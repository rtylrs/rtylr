package application

import (
	"context"
	"database/sql"
	"fmt"
	"testing"
	"time"

	"github.com/voxire/onion/internal/modules/flow/workspaces/internal/domain"
	"github.com/voxire/onion/internal/testutil"
)

func ghDeploymentBody(installation, id int64, env string, production bool, sha string) string {
	return fmt.Sprintf(`{"action":"created","installation":{"id":%d},"repository":{"id":501,"full_name":"acme/web"},
"deployment":{"id":%d,"sha":%q,"ref":"main","environment":%q,"production_environment":%t}}`,
		installation, id, sha, env, production)
}

func ghDeploymentStatusBody(id int64, env, state, envURL string) string {
	return fmt.Sprintf(`{"action":"created","installation":{"id":9001},"repository":{"id":501,"full_name":"acme/web"},
"deployment":{"id":%d,"sha":"abc","ref":"fix/t-1-login","environment":%q,"production_environment":false},
"deployment_status":{"state":%q,"environment_url":%q,"log_url":"https://ci.example/deploy/%d"}}`,
		id, env, state, envURL, id)
}

func ghBotCommentBody(installation int64, action, login, userType string, edited time.Time, body string) string {
	return fmt.Sprintf(`{"action":%q,"installation":{"id":%d},"repository":{"id":501,"full_name":"acme/web"},
"issue":{"number":7,"pull_request":{"url":"https://api.github.com/repos/acme/web/pulls/7"}},
"comment":{"id":880,"body":%q,"updated_at":%q,"user":{"login":%q,"type":%q}}}`,
		action, installation, body, edited.UTC().Format(time.RFC3339), login, userType)
}

type previewFixture struct {
	svc     *Service
	ctx     context.Context
	db      *sql.DB
	task    domain.Task
	deliver func(event, body string)
}

func newPreviewFixture(t *testing.T) previewFixture {
	t.Helper()
	svc, ctx, _, _, _ := ghLinkSvc(t)
	db := testutil.OpenDB(t)
	clean := func() {
		for _, stmt := range []string{
			`DELETE FROM flow_github_deployments WHERE business_id IN (?, ?)`,
			`DELETE FROM flow_github_pull_requests WHERE business_id IN (?, ?)`,
		} {
			if _, err := db.Exec(stmt, v2Business, ghOtherBusiness); err != nil {
				t.Fatalf("cleanup: %v", err)
			}
		}
	}
	clean()
	t.Cleanup(clean)
	p := createV2Project(ctx, t, svc, "previews", domain.VisibilityPrivate, v2UserA)
	task, err := svc.CreateTask(ctx, domain.TaskInput{ProjectID: p.ID, BusinessID: v2Business, OwnerID: v2UserA, ReporterID: v2UserA, Title: "Login"})
	if err != nil {
		t.Fatalf("CreateTask: %v", err)
	}
	if _, err := svc.CreateTaskLink(ctx, task.ID, v2Business, v2UserA, "https://github.com/acme/web/pull/7"); err != nil {
		t.Fatalf("CreateTaskLink: %v", err)
	}
	n := 0
	return previewFixture{svc: svc, ctx: ctx, db: db, task: task, deliver: func(event, body string) {
		n++
		ghWebhook(ctx, t, svc, fmt.Sprintf("preview-%d-%d", time.Now().UnixNano(), n), event, body)
	}}
}

func (f previewFixture) previews(t *testing.T) []domain.GitHubPreview {
	t.Helper()
	prs, err := f.svc.ListTaskPullRequests(f.ctx, v2UserA, v2Business, f.task.ID)
	if err != nil || len(prs) != 1 {
		t.Fatalf("ListTaskPullRequests = %+v, %v", prs, err)
	}
	return prs[0].Previews
}

func TestGitHubPreviewsOnLinkedPullRequest(t *testing.T) {
	f := newPreviewFixture(t)
	f.deliver("pull_request", ghPullRequestBody("opened", "open", false, "abc"))
	if got := f.previews(t); len(got) != 0 {
		t.Fatalf("previews before any deployment = %+v", got)
	}

	f.deliver("deployment", ghDeploymentBody(9001, 31, "Preview", false, "abc"))
	if got := f.previews(t); len(got) != 1 || got[0].State != domain.DeploymentBuilding || got[0].URL != "" {
		t.Fatalf("after the deployment started = %+v", got)
	}
	f.deliver("deployment_status", ghDeploymentStatusBody(31, "Preview", "success", "https://web-abc.vercel.app"))
	f.deliver("deployment_status", ghDeploymentStatusBody(31, "Preview", "in_progress", "")) // late delivery
	got := f.previews(t)
	if len(got) != 1 || got[0].State != domain.DeploymentReady || got[0].URL != "https://web-abc.vercel.app" ||
		got[0].LogURL != "https://ci.example/deploy/31" || got[0].Source != domain.DeploymentSourceGitHub {
		t.Fatalf("after success and a late in_progress = %+v", got)
	}
	f.deliver("deployment_status", ghDeploymentStatusBody(31, "Preview", "success", "javascript:alert(1)"))
	f.deliver("deployment_status", ghDeploymentStatusBody(31, "Preview", "success", "https://web.vercel.app@evil.example/x"))
	if got := f.previews(t); got[0].URL != "https://web-abc.vercel.app" {
		t.Fatalf("an unsafe URL replaced the preview: %+v", got)
	}

	// Production deployments are not previews, and a fork PR whose branch is
	// "main" does not pick up the base repository's deployments of main.
	f.deliver("deployment", ghDeploymentBody(9001, 32, "Production", true, "abc"))
	f.deliver("deployment", ghDeploymentBody(9001, 33, "Staging", false, "other-sha"))
	if got := f.previews(t); len(got) != 1 {
		t.Fatalf("production or another commit's deployment showed: %+v", got)
	}
}

func TestGitHubBotPreviewComments(t *testing.T) {
	f := newPreviewFixture(t)
	f.deliver("pull_request", ghPullRequestBody("opened", "open", false, "abc"))
	t0 := time.Date(2026, 12, 1, 10, 0, 0, 0, time.UTC)
	link := "https://deploy-preview-7--acme.netlify.app"

	// People and bots that are not hosting bots are never read.
	f.deliver("issue_comment", ghBotCommentBody(9001, "created", "octocat", "User", t0, "Preview "+link))
	f.deliver("issue_comment", ghBotCommentBody(9001, "created", "github-actions[bot]", "Bot", t0, "Preview "+link))
	if got := f.previews(t); len(got) != 0 {
		t.Fatalf("a person's or another bot's link became a preview: %+v", got)
	}

	f.deliver("issue_comment", ghBotCommentBody(9001, "created", "netlify[bot]", "Bot", t0, "Deploy Preview processing. "+link))
	f.deliver("issue_comment", ghBotCommentBody(9001, "edited", "netlify[bot]", "Bot", t0.Add(time.Minute), "✅ Deploy Preview ready! "+link))
	f.deliver("issue_comment", ghBotCommentBody(9001, "edited", "netlify[bot]", "Bot", t0, "Deploy Preview processing. "+link)) // older edit, late
	if got := f.previews(t); len(got) != 1 || got[0].State != domain.DeploymentReady || got[0].Source != domain.DeploymentSourceBot {
		t.Fatalf("after a ready edit and a late older one = %+v", got)
	}
	// A new push edits the same comment back to processing: it may go back.
	f.deliver("issue_comment", ghBotCommentBody(9001, "edited", "netlify[bot]", "Bot", t0.Add(2*time.Minute), "Deploy Preview processing. "+link))
	if got := f.previews(t); got[0].State != domain.DeploymentBuilding {
		t.Fatalf("a newer processing edit was ignored: %+v", got)
	}

	// Another business's installation reporting the same repository and PR
	// number keeps its own row and never reaches acme's task.
	f.deliver("issue_comment", ghBotCommentBody(9003, "created", "vercel[bot]", "Bot", t0, "| **web** | ✅ Ready | [Visit Preview](https://other-web.vercel.app) |"))
	var otherRows int
	if err := f.db.QueryRow(`SELECT COUNT(*) FROM flow_github_deployments WHERE business_id = ?`, ghOtherBusiness).Scan(&otherRows); err != nil || otherRows != 1 {
		t.Fatalf("other business rows = %d, %v", otherRows, err)
	}
	if got := f.previews(t); len(got) != 1 {
		t.Fatalf("another business's preview leaked: %+v", got)
	}

	// Deleting the comment removes its previews.
	f.deliver("issue_comment", ghBotCommentBody(9001, "deleted", "netlify[bot]", "Bot", t0.Add(3*time.Minute), ""))
	if got := f.previews(t); len(got) != 0 {
		t.Fatalf("a deleted comment's preview stayed: %+v", got)
	}
}

func TestGitHubPreviewsPruneAndFlag(t *testing.T) {
	f := newPreviewFixture(t)
	f.deliver("pull_request", ghPullRequestBody("opened", "open", false, "abc"))
	if _, err := f.db.Exec(`INSERT INTO flow_github_deployments
  (business_id, repository_id, external_id, source, sha, environment, state, updated_at)
VALUES (?, 501, 'deployment:1', 'deployment', 'abc', 'Old', 'ready', ?)`, v2Business, time.Now().Add(-31*24*time.Hour)); err != nil {
		t.Fatalf("seed old row: %v", err)
	}
	f.deliver("deployment", ghDeploymentBody(9001, 40, "Preview", false, "abc"))
	got := f.previews(t)
	if len(got) != 1 || got[0].Environment != "Preview" {
		t.Fatalf("a row untouched for 31 days was not pruned: %+v", got)
	}

	// app.flow.previews off: the webhook stores nothing and reads show none.
	f.svc.SetFeatureGate(func(_ context.Context, key string, _, _ int64) bool { return key != domain.FeaturePreviews })
	f.deliver("deployment", ghDeploymentBody(9001, 41, "Review", false, "abc"))
	var count int
	if err := f.db.QueryRow(`SELECT COUNT(*) FROM flow_github_deployments WHERE business_id = ? AND external_id = 'deployment:41'`, v2Business).Scan(&count); err != nil || count != 0 {
		t.Fatalf("stored a deployment with the flag off: %d, %v", count, err)
	}
	if got := f.previews(t); len(got) != 0 {
		t.Fatalf("previews shown with the flag off: %+v", got)
	}
}
