package application

import (
	"fmt"
	"testing"
	"time"

	"github.com/voxire/onion/internal/modules/flow/workspaces/internal/domain"
	"github.com/voxire/onion/internal/testutil"
)

func ghDeploymentBody(installation, id int64, env string, production bool, sha string) string {
	return fmt.Sprintf(`{"action":"created","installation":{"id":%d},"repository":{"id":501,"full_name":"acme/web"},
"deployment":{"id":%d,"sha":%q,"ref":"fix/t-1-login","environment":%q,"production_environment":%t}}`,
		installation, id, sha, env, production)
}

func ghDeploymentStatusBody(id int64, env, state, envURL string) string {
	return fmt.Sprintf(`{"action":"created","installation":{"id":9001},"repository":{"id":501,"full_name":"acme/web"},
"deployment":{"id":%d,"sha":"abc","ref":"fix/t-1-login","environment":%q,"production_environment":false},
"deployment_status":{"state":%q,"environment_url":%q,"log_url":"https://ci.example/deploy/%d"}}`,
		id, env, state, envURL, id)
}

func ghBotCommentBody(installation int64, action, login, userType, body string) string {
	return fmt.Sprintf(`{"action":%q,"installation":{"id":%d},"repository":{"id":501,"full_name":"acme/web"},
"issue":{"number":7,"pull_request":{"url":"https://api.github.com/repos/acme/web/pulls/7"}},
"comment":{"id":880,"body":%q,"user":{"login":%q,"type":%q}}}`, action, installation, body, login, userType)
}

func TestGitHubPreviewsOnLinkedPullRequest(t *testing.T) {
	svc, ctx, _, _, _ := ghLinkSvc(t)
	db := testutil.OpenDB(t)
	clean := func() {
		if _, err := db.Exec(`DELETE FROM flow_github_deployments WHERE business_id IN (?, ?)`, v2Business, ghOtherBusiness); err != nil {
			t.Fatalf("cleanup: %v", err)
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
	deliver := func(event, body string) {
		n++
		ghWebhook(ctx, t, svc, fmt.Sprintf("preview-%d-%d", time.Now().UnixNano(), n), event, body)
	}
	previews := func() []domain.GitHubPreview {
		prs, err := svc.ListTaskPullRequests(ctx, v2UserA, v2Business, task.ID)
		if err != nil || len(prs) != 1 {
			t.Fatalf("ListTaskPullRequests = %+v, %v", prs, err)
		}
		return prs[0].Previews
	}

	deliver("pull_request", ghPullRequestBody("opened", "open", false, "abc"))
	if got := previews(); len(got) != 0 {
		t.Fatalf("previews before any deployment = %+v", got)
	}

	deliver("deployment", ghDeploymentBody(9001, 31, "Preview", false, "abc"))
	if got := previews(); len(got) != 1 || got[0].State != domain.DeploymentBuilding || got[0].URL != "" {
		t.Fatalf("after the deployment started = %+v", got)
	}
	deliver("deployment_status", ghDeploymentStatusBody(31, "Preview", "success", "https://web-abc.vercel.app"))
	deliver("deployment_status", ghDeploymentStatusBody(31, "Preview", "in_progress", "")) // late delivery
	got := previews()
	if len(got) != 1 || got[0].State != domain.DeploymentReady || got[0].URL != "https://web-abc.vercel.app" ||
		got[0].LogURL != "https://ci.example/deploy/31" || got[0].Source != domain.DeploymentSourceGitHub {
		t.Fatalf("after success and a late in_progress = %+v", got)
	}
	deliver("deployment_status", ghDeploymentStatusBody(31, "Preview", "success", "javascript:alert(1)"))
	if got := previews(); got[0].URL != "https://web-abc.vercel.app" {
		t.Fatalf("a non-web URL replaced the preview: %+v", got)
	}

	// Production deployments are not previews.
	deliver("deployment", ghDeploymentBody(9001, 32, "Production", true, "abc"))
	if got := previews(); len(got) != 1 {
		t.Fatalf("a production deployment showed as a preview: %+v", got)
	}

	// A person pasting a preview link is not a preview; a bot's comment is,
	// and editing it updates the same row.
	deliver("issue_comment", ghBotCommentBody(9001, "created", "octocat", "User", "Try https://deploy-preview-7--acme.netlify.app"))
	if got := previews(); len(got) != 1 {
		t.Fatalf("a person's comment became a preview: %+v", got)
	}
	time.Sleep(1100 * time.Millisecond) // updated_at has second precision
	deliver("issue_comment", ghBotCommentBody(9001, "created", "netlify[bot]", "Bot",
		"Deploy Preview for acme processing. 😎 Deploy Preview https://deploy-preview-7--acme.netlify.app"))
	time.Sleep(1100 * time.Millisecond)
	deliver("issue_comment", ghBotCommentBody(9001, "edited", "netlify[bot]", "Bot",
		"✅ Deploy Preview for acme ready! 😎 Deploy Preview https://deploy-preview-7--acme.netlify.app"))
	got = previews()
	if len(got) != 2 || got[0].Environment != "Netlify" || got[0].State != domain.DeploymentReady ||
		got[0].Source != domain.DeploymentSourceBot || got[1].Environment != "Preview" {
		t.Fatalf("previews after the bot comment and its edit (newest first) = %+v", got)
	}

	// Another business's installation reporting the same repository and PR
	// number never reaches acme's task.
	deliver("issue_comment", ghBotCommentBody(9003, "created", "vercel[bot]", "Bot",
		"| **web** | ✅ Ready | [Visit Preview](https://other-web.vercel.app) |"))
	if got := previews(); len(got) != 2 {
		t.Fatalf("another business's preview leaked: %+v", got)
	}
}
