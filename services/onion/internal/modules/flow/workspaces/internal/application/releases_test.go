package application

import (
	"errors"
	"fmt"
	"testing"
	"time"

	"github.com/voxire/onion/internal/modules/flow/workspaces/internal/domain"
	"github.com/voxire/onion/internal/testutil"
)

func ghPullRequestNumberBody(number int64, state string, merged bool) string {
	return fmt.Sprintf(`{"action":"closed","installation":{"id":9001},"repository":{"id":501,"full_name":"acme/web"},
"pull_request":{"number":%d,"title":"PR %d","state":%q,"draft":false,"merged":%t,
"html_url":"https://github.com/acme/web/pull/%d","head":{"sha":"sha%d","ref":"branch-%d"}}}`,
		number, number, state, merged, number, number, number)
}

func ghProductionStatusBody(id int64, env, ref string, production bool) string {
	return fmt.Sprintf(`{"action":"created","installation":{"id":9001},"repository":{"id":501,"full_name":"acme/web"},
"deployment":{"id":%d,"sha":"0123456789abcdef","ref":%q,"environment":%q,"production_environment":%t},
"deployment_status":{"state":"success","environment_url":"https://acme.example"}}`, id, ref, env, production)
}

func ghReleaseBody(id int64, tag string, draft bool) string {
	return fmt.Sprintf(`{"action":"published","installation":{"id":9001},"repository":{"id":501,"full_name":"acme/web"},
"release":{"id":%d,"tag_name":%q,"html_url":"https://github.com/acme/web/releases/tag/%s","draft":%t,"prerelease":false}}`,
		id, tag, tag, draft)
}

func TestReleasesFromDeploysTagsAndMarkReleased(t *testing.T) {
	svc, ctx, _, _, _ := ghLinkSvc(t)
	db := testutil.OpenDB(t)
	p := createV2Project(ctx, t, svc, "releases", domain.VisibilityPrivate, v2UserA)
	clean := func() {
		for _, stmt := range []string{
			`DELETE rt FROM flow_release_tasks rt JOIN flow_releases r ON r.id = rt.release_id WHERE r.business_id IN (?, ?)`,
			`DELETE FROM flow_releases WHERE business_id IN (?, ?)`,
			`DELETE FROM flow_github_deployments WHERE business_id IN (?, ?)`,
			`DELETE FROM flow_github_pull_requests WHERE business_id IN (?, ?)`,
			`DELETE FROM flow_project_repositories WHERE business_id IN (?, ?)`,
		} {
			if _, err := db.Exec(stmt, v2Business, ghOtherBusiness); err != nil {
				t.Fatalf("cleanup: %v", err)
			}
		}
	}
	clean()
	t.Cleanup(clean)
	if _, err := db.Exec(`INSERT INTO flow_project_repositories (business_id, project_id, installation_id, repository_id, full_name, added_by)
VALUES (?, ?, 9001, 501, 'acme/web', ?)`, v2Business, p.ID, v2UserA); err != nil {
		t.Fatalf("pick repository: %v", err)
	}

	newTask := func(title string, pr int64) domain.Task {
		task, err := svc.CreateTask(ctx, domain.TaskInput{ProjectID: p.ID, BusinessID: v2Business, OwnerID: v2UserA, ReporterID: v2UserA, Title: title})
		if err != nil {
			t.Fatalf("CreateTask: %v", err)
		}
		if pr > 0 {
			if _, err := svc.CreateTaskLink(ctx, task.ID, v2Business, v2UserA, fmt.Sprintf("https://github.com/acme/web/pull/%d", pr)); err != nil {
				t.Fatalf("CreateTaskLink: %v", err)
			}
		}
		return task
	}
	shipped := newTask("Login", 7)
	later := newTask("Signup", 8)
	manual := newTask("Copy fix", 0)

	n := 0
	deliver := func(event, body string) {
		n++
		ghWebhook(ctx, t, svc, fmt.Sprintf("release-%d-%d", time.Now().UnixNano(), n), event, body)
	}
	releases := func() []domain.Release {
		rels, err := svc.ListProjectReleases(ctx, v2UserA, v2Business, p.ID)
		if err != nil {
			t.Fatalf("ListProjectReleases: %v", err)
		}
		return rels
	}
	releasedIn := func(task domain.Task) string {
		tasks := []domain.Task{{ID: task.ID, BusinessID: v2Business}}
		if err := svc.attachTaskReleases(ctx, tasks); err != nil {
			t.Fatalf("attachTaskReleases: %v", err)
		}
		return tasks[0].ReleasedVersion
	}

	deliver("pull_request", ghPullRequestNumberBody(7, "closed", true))
	deliver("pull_request", ghPullRequestNumberBody(8, "open", false))

	// A preview deploy ships nothing; a production deploy ships merged work.
	deliver("deployment_status", ghProductionStatusBody(40, "Preview", "v1.4", false))
	if got := releases(); len(got) != 0 {
		t.Fatalf("a preview deploy made a release: %+v", got)
	}
	deliver("deployment_status", ghProductionStatusBody(41, "production", "v1.4", true))
	deliver("deployment_status", ghProductionStatusBody(41, "production", "v1.4", true)) // a second success
	got := releases()
	if len(got) != 1 || got[0].Version != "v1.4" || got[0].Source != domain.ReleaseSourceDeployment ||
		len(got[0].Tasks) != 1 || got[0].Tasks[0].ID != shipped.ID || len(got[0].Tasks[0].PullRequests) != 1 ||
		got[0].Tasks[0].PullRequests[0].Ref != "acme/web#7" {
		t.Fatalf("after the production deploy: %+v", got)
	}
	if v := releasedIn(shipped); v != "v1.4" {
		t.Fatalf("shipped task released in %q", v)
	}
	if v := releasedIn(later); v != "" {
		t.Fatalf("an open PR's task was released in %q", v)
	}

	// Nothing new merged: another deploy records no empty release.
	deliver("deployment_status", ghProductionStatusBody(42, "production", "main", true))
	if got := releases(); len(got) != 1 {
		t.Fatalf("a deploy with nothing new made a release: %+v", got)
	}

	// A draft GitHub release is ignored; a published one ships PR 8.
	deliver("pull_request", ghPullRequestNumberBody(8, "closed", true))
	deliver("release", ghReleaseBody(900, "v1.5", true))
	if got := releases(); len(got) != 1 {
		t.Fatalf("a draft release made a release: %+v", got)
	}
	time.Sleep(1100 * time.Millisecond) // released_at has second precision
	deliver("release", ghReleaseBody(901, "v1.5", false))
	got = releases()
	if len(got) != 2 || got[0].Version != "v1.5" || got[0].Source != domain.ReleaseSourceTag || len(got[0].Tasks) != 1 ||
		got[0].Tasks[0].ID != later.ID {
		t.Fatalf("after the GitHub release (newest first): %+v", got)
	}

	// Mark released by hand: an already released task is skipped.
	if _, err := svc.CreateRelease(ctx, v2UserA, v2Business, p.ID, "   ", []int64{manual.ID}); !errors.Is(err, domain.ErrInvalidReleaseVersion) {
		t.Fatalf("blank version: %v", err)
	}
	if _, err := svc.CreateRelease(ctx, v2UserA, v2Business, p.ID, "v1.6", []int64{shipped.ID}); !errors.Is(err, domain.ErrReleaseHasNoTasks) {
		t.Fatalf("only released tasks: %v", err)
	}
	if _, err := svc.CreateRelease(ctx, v2UserB, v2Business, p.ID, "v1.6", []int64{manual.ID}); !errors.Is(err, domain.ErrUnauthorized) {
		t.Fatalf("a non-member marked released: %v", err)
	}
	rel, err := svc.CreateRelease(ctx, v2UserA, v2Business, p.ID, " v1.6 ", []int64{manual.ID, shipped.ID})
	if err != nil || rel.Version != "v1.6" || rel.Source != domain.ReleaseSourceManual {
		t.Fatalf("CreateRelease = %+v, %v", rel, err)
	}
	if v := releasedIn(manual); v != "v1.6" {
		t.Fatalf("manual task released in %q", v)
	}
	if v := releasedIn(shipped); v != "v1.4" {
		t.Fatalf("an already released task moved to %q", v)
	}

	// The private project's releases stay with its members and business.
	if _, err := svc.ListProjectReleases(ctx, v2UserB, v2Business, p.ID); !errors.Is(err, domain.ErrUnauthorized) {
		t.Fatalf("a non-member listed releases: %v", err)
	}
	other := []domain.Task{{ID: manual.ID, BusinessID: ghOtherBusiness}}
	if err := svc.attachTaskReleases(ctx, other); err != nil || other[0].ReleasedVersion != "" {
		t.Fatalf("another business saw %q, %v", other[0].ReleasedVersion, err)
	}
}

func TestReleaseVersionFromDeployment(t *testing.T) {
	at := time.Date(2026, 11, 30, 10, 0, 0, 0, time.UTC)
	for _, tc := range []struct{ ref, sha, want string }{
		{"v1.4", "abcdef123", "v1.4"},
		{"refs/tags/2.0.1", "abcdef123", "2.0.1"},
		{"main", "abcdef123", "abcdef1"},
		{"main", "", "2026-11-30"},
	} {
		if got := domain.ReleaseVersionFromDeployment(tc.ref, tc.sha, at); got != tc.want {
			t.Errorf("ReleaseVersionFromDeployment(%q, %q) = %q, want %q", tc.ref, tc.sha, got, tc.want)
		}
	}
}
