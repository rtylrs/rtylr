package application

import (
	"context"
	"errors"
	"fmt"
	"strings"
	"testing"
	"time"

	"github.com/voxire/onion/internal/modules/flow/workspaces/internal/domain"
	"github.com/voxire/onion/internal/platform/wsbus"
	"github.com/voxire/onion/internal/testutil"
)

func ghMergedPullRequestBody(number int64, mergedAt time.Time, mergeSHA string) string {
	return fmt.Sprintf(`{"action":"closed","installation":{"id":9001},"repository":{"id":501,"full_name":"acme/web"},
"pull_request":{"number":%d,"title":"PR %d","state":"closed","draft":false,"merged":true,"merged_at":%q,
"merge_commit_sha":%q,"html_url":"https://github.com/acme/web/pull/%d","head":{"sha":"head%d","ref":"branch-%d"}}}`,
		number, number, mergedAt.UTC().Format(time.RFC3339), mergeSHA, number, number, number)
}

func ghProductionStatusBody(installation, id int64, env, ref, sha string, production bool, created time.Time) string {
	return fmt.Sprintf(`{"action":"created","installation":{"id":%d},"repository":{"id":501,"full_name":"acme/web"},
"deployment":{"id":%d,"sha":%q,"ref":%q,"environment":%q,"production_environment":%t,"created_at":%q},
"deployment_status":{"state":"success","environment_url":"https://acme.example"}}`,
		installation, id, sha, ref, env, production, created.UTC().Format(time.RFC3339))
}

func ghReleaseBody(id int64, tag string, draft bool, published time.Time) string {
	return fmt.Sprintf(`{"action":"published","installation":{"id":9001},"repository":{"id":501,"full_name":"acme/web"},
"release":{"id":%d,"tag_name":%q,"html_url":"https://github.com/acme/web/releases/tag/%s","draft":%t,"prerelease":false,
"published_at":%q}}`, id, tag, tag, draft, published.UTC().Format(time.RFC3339))
}

type releaseFixture struct {
	svc     *Service
	ctx     context.Context
	app     *fakeGitHubApp
	project domain.Project
	deliver func(event, body string)
	newTask func(title string, pr int64) domain.Task
}

func newReleaseFixture(t *testing.T) releaseFixture {
	t.Helper()
	svc, ctx, app, _, _ := ghLinkSvc(t)
	app.contains = map[string]bool{}
	db := testutil.OpenDB(t)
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
	p := createV2Project(ctx, t, svc, "releases", domain.VisibilityPrivate, v2UserA)
	if _, err := db.Exec(`INSERT INTO flow_project_repositories (business_id, project_id, installation_id, repository_id, full_name, added_by)
VALUES (?, ?, 9001, 501, 'acme/web', ?)`, v2Business, p.ID, v2UserA); err != nil {
		t.Fatalf("pick repository: %v", err)
	}
	n := 0
	f := releaseFixture{svc: svc, ctx: ctx, app: app, project: p}
	f.deliver = func(event, body string) {
		n++
		ghWebhook(ctx, t, svc, fmt.Sprintf("release-%d-%d", time.Now().UnixNano(), n), event, body)
	}
	f.newTask = func(title string, pr int64) domain.Task {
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
	return f
}

func (f releaseFixture) releases(t *testing.T) []domain.Release {
	t.Helper()
	rels, _, err := f.svc.ListProjectReleases(f.ctx, v2UserA, v2Business, f.project.ID, 50, 0)
	if err != nil {
		t.Fatalf("ListProjectReleases: %v", err)
	}
	return rels
}

// foreignTask creates a task in another business's project, removed after the
// test, and returns its id.
func (f releaseFixture) foreignTask(t *testing.T) int64 {
	t.Helper()
	p, err := f.svc.CreateProject(f.ctx, domain.ProjectInput{
		BusinessID: ghOtherBusiness, OwnerID: v2UserB, Name: "foreign releases", Description: "v2 test",
		Icon: "🧪", Color: "#64C5B9", Visibility: domain.VisibilityPrivate, CreatedBy: v2UserB,
	})
	if err != nil {
		t.Fatalf("CreateProject(other business): %v", err)
	}
	db := testutil.OpenDB(t)
	t.Cleanup(func() {
		_, _ = db.Exec("DELETE FROM flow_tasks WHERE project_id = ?", p.ID)
		_, _ = db.Exec("DELETE FROM flow_project_members WHERE project_id = ?", p.ID)
		_, _ = db.Exec("DELETE FROM flow_projects WHERE id = ?", p.ID)
	})
	task, err := f.svc.CreateTask(f.ctx, domain.TaskInput{ProjectID: p.ID, BusinessID: ghOtherBusiness, OwnerID: v2UserB, ReporterID: v2UserB, Title: "Foreign"})
	if err != nil {
		t.Fatalf("CreateTask(other business): %v", err)
	}
	return task.ID
}

func (f releaseFixture) releasedIn(t *testing.T, task domain.Task) string {
	t.Helper()
	tasks := []domain.Task{{ID: task.ID, BusinessID: v2Business}}
	if err := f.svc.attachTaskReleases(f.ctx, tasks); err != nil {
		t.Fatalf("attachTaskReleases: %v", err)
	}
	return tasks[0].ReleasedVersion
}

func TestReleasesShipOnlyWhatTheDeployContains(t *testing.T) {
	f := newReleaseFixture(t)
	login, signup := f.newTask("Login", 7), f.newTask("Signup", 8)
	t0 := time.Date(2026, 12, 1, 10, 0, 0, 0, time.UTC)

	f.deliver("pull_request", ghMergedPullRequestBody(7, t0, "m7"))
	f.app.contains["m7...sha-a"] = true

	// A preview deploy ships nothing.
	f.deliver("deployment_status", ghProductionStatusBody(9001, 40, "Preview", "v1.4", "sha-a", false, t0.Add(time.Hour)))
	if got := f.releases(t); len(got) != 0 {
		t.Fatalf("a preview deploy made a release: %+v", got)
	}

	// A production deploy that contains PR 7 releases its task only.
	f.deliver("deployment_status", ghProductionStatusBody(9001, 41, "production", "v1.4", "sha-a", true, t0.Add(time.Hour)))
	got := f.releases(t)
	if len(got) != 1 || got[0].Version != "v1.4" || len(got[0].Tasks) != 1 || got[0].Tasks[0].ID != login.ID ||
		got[0].Tasks[0].PullRequests[0].Ref != "acme/web#7" {
		t.Fatalf("after the production deploy: %+v", got)
	}

	// PR 8 merges. A redelivery of the old deploy never appends it.
	f.deliver("pull_request", ghMergedPullRequestBody(8, t0.Add(2*time.Hour), "m8"))
	f.app.contains["m8...sha-a"] = true // even if GitHub said so
	f.deliver("deployment_status", ghProductionStatusBody(9001, 41, "production", "v1.4", "sha-a", true, t0.Add(time.Hour)))
	if got := f.releases(t); len(got) != 1 || len(got[0].Tasks) != 1 {
		t.Fatalf("a redelivery appended to the old release: %+v", got)
	}

	// A deploy that started before PR 8 merged does not ship it, and neither
	// does a rollback to a commit that does not contain it.
	f.app.contains["m8...sha-b"] = true
	f.deliver("deployment_status", ghProductionStatusBody(9001, 42, "production", "main", "sha-b", true, t0.Add(90*time.Minute)))
	f.deliver("deployment_status", ghProductionStatusBody(9001, 43, "production", "main", "sha-old", true, t0.Add(3*time.Hour)))
	if v := f.releasedIn(t, signup); v != "" || len(f.releases(t)) != 1 {
		t.Fatalf("an early deploy or a rollback released PR 8 in %q", v)
	}

	// A deploy after the merge that contains it ships it, named after its commit.
	f.app.contains["m8...sha-c1234567"] = true
	f.deliver("deployment_status", ghProductionStatusBody(9001, 44, "production", "main", "sha-c1234567", true, t0.Add(3*time.Hour)))
	if v := f.releasedIn(t, signup); v != "sha-c12" {
		t.Fatalf("PR 8 released in %q, want the short commit", v)
	}

	// Another business reporting the same repository id releases nothing in acme.
	f.deliver("deployment_status", ghProductionStatusBody(9003, 45, "production", "v9", "sha-a", true, t0.Add(4*time.Hour)))
	if got := f.releases(t); len(got) != 2 {
		t.Fatalf("another business's deploy changed acme's releases: %+v", got)
	}
}

func TestReleaseFromGitHubReleaseTag(t *testing.T) {
	f := newReleaseFixture(t)
	task := f.newTask("Search", 9)
	t0 := time.Date(2026, 12, 1, 10, 0, 0, 0, time.UTC)
	f.deliver("pull_request", ghMergedPullRequestBody(9, t0, "m9"))
	f.app.contains["m9...v1.5"] = true
	f.deliver("release", ghReleaseBody(900, "v1.5", true, t0.Add(time.Hour)))
	if got := f.releases(t); len(got) != 0 {
		t.Fatalf("a draft release made a release: %+v", got)
	}
	f.deliver("release", ghReleaseBody(901, "v1.5", false, t0.Add(time.Hour)))
	if v := f.releasedIn(t, task); v != "v1.5" {
		t.Fatalf("tagged task released in %q", v)
	}
}

func TestMarkReleasedUndoAndPermissions(t *testing.T) {
	f := newReleaseFixture(t)
	a, b := f.newTask("Copy fix", 0), f.newTask("Icon fix", 0)
	other := createV2Project(f.ctx, t, f.svc, "other", domain.VisibilityPrivate, v2UserA)
	elsewhere, err := f.svc.CreateTask(f.ctx, domain.TaskInput{ProjectID: other.ID, BusinessID: v2Business, OwnerID: v2UserA, ReporterID: v2UserA, Title: "Elsewhere"})
	if err != nil {
		t.Fatalf("CreateTask: %v", err)
	}
	if err := f.svc.AddProjectMember(f.ctx, domain.AddProjectMemberInput{ProjectID: f.project.ID, BusinessID: v2Business, UserID: v2UserB, Role: domain.FlowRoleViewer, AddedBy: v2UserA}); err != nil {
		t.Fatalf("AddProjectMember: %v", err)
	}

	for _, bad := range []string{"   ", "v1\nv2", "v1\x00"} {
		if _, err := f.svc.CreateRelease(f.ctx, v2UserA, v2Business, f.project.ID, bad, []int64{a.ID}); !errors.Is(err, domain.ErrInvalidReleaseVersion) {
			t.Fatalf("version %q: %v", bad, err)
		}
	}
	if _, err := f.svc.CreateRelease(f.ctx, v2UserB, v2Business, f.project.ID, "v1.6", []int64{a.ID}); !errors.Is(err, domain.ErrUnauthorized) {
		t.Fatalf("a project viewer marked released: %v", err)
	}
	if _, err := f.svc.CreateRelease(f.ctx, v2UserA, v2Business, f.project.ID, "v1.6", []int64{elsewhere.ID}); !errors.Is(err, domain.ErrReleaseHasNoTasks) {
		t.Fatalf("another project's task was released: %v", err)
	}
	foreign := f.foreignTask(t)
	if _, err := f.svc.CreateRelease(f.ctx, v2UserA, v2Business, f.project.ID, "v1.6", []int64{foreign}); !errors.Is(err, domain.ErrReleaseHasNoTasks) {
		t.Fatalf("another business's task was released: %v", err)
	}
	rel, err := f.svc.CreateRelease(f.ctx, v2UserA, v2Business, f.project.ID, " v1.6 ", []int64{a.ID, b.ID, elsewhere.ID, foreign})
	if err != nil || rel.Version != "v1.6" || len(rel.Tasks) != 2 {
		t.Fatalf("CreateRelease = %+v, %v", rel, err)
	}
	if _, err := f.svc.CreateRelease(f.ctx, v2UserA, v2Business, f.project.ID, "v1.7", []int64{a.ID}); !errors.Is(err, domain.ErrReleaseHasNoTasks) {
		t.Fatalf("an already released task was released again: %v", err)
	}
	if v := f.releasedIn(t, a); v != "v1.6" {
		t.Fatalf("task released in %q", v)
	}
	other2 := []domain.Task{{ID: a.ID, BusinessID: ghOtherBusiness}}
	if err := f.svc.attachTaskReleases(f.ctx, other2); err != nil || other2[0].ReleasedVersion != "" {
		t.Fatalf("another business saw %q, %v", other2[0].ReleasedVersion, err)
	}

	// Pages: one per page, the total counts both.
	if _, err := f.svc.CreateRelease(f.ctx, v2UserA, v2Business, f.project.ID, "v1.8", []int64{elsewhere.ID}); !errors.Is(err, domain.ErrReleaseHasNoTasks) {
		t.Fatalf("elsewhere: %v", err)
	}
	page, total, err := f.svc.ListProjectReleases(f.ctx, v2UserA, v2Business, f.project.ID, 1, 0)
	if err != nil || len(page) != 1 || total != 1 {
		t.Fatalf("page = %+v, total %d, %v", page, total, err)
	}
	if _, _, err := f.svc.ListProjectReleases(f.ctx, v2UserB+1, v2Business, f.project.ID, 10, 0); !errors.Is(err, domain.ErrUnauthorized) {
		t.Fatalf("a non-member listed releases: %v", err)
	}

	// Undo: viewers and other businesses cannot; a member can, and the tasks
	// can ship again.
	if err := f.svc.DeleteRelease(f.ctx, v2UserB, v2Business, rel.ID); !errors.Is(err, domain.ErrUnauthorized) {
		t.Fatalf("a viewer undid a release: %v", err)
	}
	if err := f.svc.DeleteRelease(f.ctx, v2UserB, ghOtherBusiness, rel.ID); !errors.Is(err, domain.ErrReleaseNotFound) {
		t.Fatalf("another business reached the release: %v", err)
	}
	if err := f.svc.DeleteRelease(f.ctx, v2UserA, v2Business, rel.ID); err != nil {
		t.Fatalf("DeleteRelease: %v", err)
	}
	if v := f.releasedIn(t, a); v != "" {
		t.Fatalf("an undone task still says %q", v)
	}
	if _, err := f.svc.CreateRelease(f.ctx, v2UserA, v2Business, f.project.ID, "v1.6.1", []int64{a.ID}); err != nil {
		t.Fatalf("an undone task could not ship again: %v", err)
	}
}

func TestReleasesOffWithTheFlag(t *testing.T) {
	f := newReleaseFixture(t)
	task := f.newTask("Login", 7)
	t0 := time.Date(2026, 12, 1, 10, 0, 0, 0, time.UTC)
	f.deliver("pull_request", ghMergedPullRequestBody(7, t0, "m7"))
	f.app.contains["m7...sha-a"] = true
	f.svc.SetFeatureGate(func(_ context.Context, key string, _, _ int64) bool { return key != domain.FeatureReleases })

	f.deliver("deployment_status", ghProductionStatusBody(9001, 41, "production", "v1.4", "sha-a", true, t0.Add(time.Hour)))
	if v := f.releasedIn(t, task); v != "" {
		t.Fatalf("a deploy released a task with the flag off: %q", v)
	}
	if _, _, err := f.svc.ListProjectReleases(f.ctx, v2UserA, v2Business, f.project.ID, 10, 0); !errors.Is(err, domain.ErrFeatureOff) {
		t.Fatalf("listing with the flag off: %v", err)
	}
	if _, err := f.svc.CreateRelease(f.ctx, v2UserA, v2Business, f.project.ID, "v1", []int64{task.ID}); !errors.Is(err, domain.ErrFeatureOff) {
		t.Fatalf("marking released with the flag off: %v", err)
	}
}

func TestReleaseVersionNames(t *testing.T) {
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
	for name, want := range map[string]bool{"v1.4": true, "2.0.1": true, "3f9c2a1": false, "abcdef1": false, "2026-11-30": false} {
		if got := domain.IsVersionName(name); got != want {
			t.Errorf("IsVersionName(%q) = %v, want %v", name, got, want)
		}
	}
}

func TestReleaseChangelogAndInternalOnly(t *testing.T) {
	f := newReleaseFixture(t)
	public, private, outside := f.newTask("Faster search", 0), f.newTask("Rotate keys", 0), f.newTask("Not shipped", 0)
	rel, err := f.svc.CreateRelease(f.ctx, v2UserA, v2Business, f.project.ID, "v2.0", []int64{public.ID, private.ID})
	if err != nil {
		t.Fatalf("CreateRelease: %v", err)
	}
	if err := f.svc.AddProjectMember(f.ctx, domain.AddProjectMemberInput{ProjectID: f.project.ID, BusinessID: v2Business, UserID: v2UserB, Role: domain.FlowRoleViewer, AddedBy: v2UserA}); err != nil {
		t.Fatalf("AddProjectMember: %v", err)
	}
	if cl, err := f.svc.ReleaseChangelog(f.ctx, v2UserA, v2Business, rel.ID); err != nil || cl.UpdatedAt != nil || cl.Language != "en" {
		t.Fatalf("a new release already has a changelog: %+v, %v", cl, err)
	}

	// Saves tell the project's open Releases views.
	hubCtx, cancel := context.WithCancel(context.Background())
	t.Cleanup(cancel)
	wsbus.SetDefault(hubCtx, wsbus.New(func(context.Context, int64, string) bool { return true }))
	board := dialTopic(hubCtx, t, v2UserA, fmt.Sprintf("project:%d", f.project.ID))

	if err := f.svc.SetReleaseTaskInternal(f.ctx, v2UserA, v2Business, rel.ID, private.ID, true); err != nil {
		t.Fatalf("SetReleaseTaskInternal: %v", err)
	}
	for name, tc := range map[string]struct {
		caller, business, task int64
		want                   error
	}{
		"a task outside the release": {v2UserA, v2Business, outside.ID, domain.ErrReleaseNotFound},
		"a project viewer":           {v2UserB, v2Business, public.ID, domain.ErrUnauthorized},
		"a non-member":               {v2UserB + 1, v2Business, public.ID, domain.ErrUnauthorized},
		"another business":           {v2UserB, ghOtherBusiness, public.ID, domain.ErrReleaseNotFound},
	} {
		if err := f.svc.SetReleaseTaskInternal(f.ctx, tc.caller, tc.business, rel.ID, tc.task, true); !errors.Is(err, tc.want) {
			t.Fatalf("SetReleaseTaskInternal by %s: %v, want %v", name, err, tc.want)
		}
	}
	for _, task := range f.releases(t)[0].Tasks {
		if task.InternalOnly != (task.ID == private.ID) {
			t.Fatalf("internal flags = %+v", f.releases(t)[0].Tasks)
		}
	}

	if err := f.svc.SaveReleaseChangelog(f.ctx, v2UserA, v2Business, rel.ID, "## v2.0 team notes", "## v2.0", "ar"); err != nil {
		t.Fatalf("SaveReleaseChangelog: %v", err)
	}
	if n := countType(board.recorded(), releaseUpdatedEvent); n != 2 {
		t.Fatalf("release.updated events on the project = %d, want 2 (tick and save)", n)
	}

	// Members read both versions; a viewer reads the client one only.
	cl, err := f.svc.ReleaseChangelog(f.ctx, v2UserA, v2Business, rel.ID)
	if err != nil || cl.Internal != "## v2.0 team notes" || cl.Client != "## v2.0" || cl.Language != "ar" ||
		cl.UpdatedAt == nil || !cl.InternalVisible {
		t.Fatalf("member's changelog = %+v, %v", cl, err)
	}
	cl, err = f.svc.ReleaseChangelog(f.ctx, v2UserB, v2Business, rel.ID)
	if err != nil || cl.Internal != "" || cl.InternalVisible || cl.Client != "## v2.0" {
		t.Fatalf("viewer's changelog = %+v, %v", cl, err)
	}
	if _, err := f.svc.ReleaseChangelog(f.ctx, v2UserB+1, v2Business, rel.ID); !errors.Is(err, domain.ErrUnauthorized) {
		t.Fatalf("a non-member read the changelog: %v", err)
	}
	if _, err := f.svc.ReleaseChangelog(f.ctx, v2UserB, ghOtherBusiness, rel.ID); !errors.Is(err, domain.ErrReleaseNotFound) {
		t.Fatalf("another business read the changelog: %v", err)
	}
	if rels := f.releases(t); rels[0].ChangelogUpdatedAt == nil {
		t.Fatalf("the list does not say a changelog was saved: %+v", rels[0])
	}

	// The limit counts characters: 20,000 Arabic letters (40,000 bytes) fit.
	arabic := strings.Repeat("ب", domain.MaxChangelogLength)
	if err := f.svc.SaveReleaseChangelog(f.ctx, v2UserA, v2Business, rel.ID, arabic, arabic, "ar"); err != nil {
		t.Fatalf("20000 Arabic characters: %v", err)
	}
	if cl, _ := f.svc.ReleaseChangelog(f.ctx, v2UserA, v2Business, rel.ID); cl.Client != arabic {
		t.Fatalf("the Arabic changelog came back with %d characters", len([]rune(cl.Client)))
	}
	for name, tc := range map[string]struct {
		caller, business int64
		internal, lang   string
		want             error
	}{
		"an unknown language": {v2UserA, v2Business, "x", "fr", domain.ErrInvalidChangelog},
		"20001 characters":    {v2UserA, v2Business, arabic + "ب", "ar", domain.ErrInvalidChangelog},
		"a project viewer":    {v2UserB, v2Business, "x", "en", domain.ErrUnauthorized},
		"a non-member":        {v2UserB + 1, v2Business, "x", "en", domain.ErrUnauthorized},
		"another business":    {v2UserB, ghOtherBusiness, "x", "en", domain.ErrReleaseNotFound},
	} {
		if err := f.svc.SaveReleaseChangelog(f.ctx, tc.caller, tc.business, rel.ID, tc.internal, "", tc.lang); !errors.Is(err, tc.want) {
			t.Fatalf("SaveReleaseChangelog with %s: %v, want %v", name, err, tc.want)
		}
	}
}

func TestReleaseChangelogOffWithTheFlag(t *testing.T) {
	f := newReleaseFixture(t)
	task := f.newTask("Faster search", 0)
	rel, err := f.svc.CreateRelease(f.ctx, v2UserA, v2Business, f.project.ID, "v2.0", []int64{task.ID})
	if err != nil {
		t.Fatalf("CreateRelease: %v", err)
	}
	// Releases on, changelog off: the release stays, its changelog does not.
	f.svc.SetFeatureGate(func(_ context.Context, key string, _, _ int64) bool { return key != domain.FeatureChangelog })
	if _, err := f.svc.ReleaseChangelog(f.ctx, v2UserA, v2Business, rel.ID); !errors.Is(err, domain.ErrFeatureOff) {
		t.Fatalf("reading with the flag off: %v", err)
	}
	if err := f.svc.SaveReleaseChangelog(f.ctx, v2UserA, v2Business, rel.ID, "x", "x", "en"); !errors.Is(err, domain.ErrFeatureOff) {
		t.Fatalf("saving with the flag off: %v", err)
	}
	if err := f.svc.SetReleaseTaskInternal(f.ctx, v2UserA, v2Business, rel.ID, task.ID, true); !errors.Is(err, domain.ErrFeatureOff) {
		t.Fatalf("ticking internal with the flag off: %v", err)
	}
	if got := f.releases(t); len(got) != 1 || got[0].Tasks[0].InternalOnly {
		t.Fatalf("the release changed with the changelog off: %+v", got)
	}
	// Changelog on but releases off: a changelog needs its release.
	f.svc.SetFeatureGate(func(_ context.Context, key string, _, _ int64) bool { return key != domain.FeatureReleases })
	if err := f.svc.SaveReleaseChangelog(f.ctx, v2UserA, v2Business, rel.ID, "x", "x", "en"); !errors.Is(err, domain.ErrFeatureOff) {
		t.Fatalf("saving with releases off: %v", err)
	}
}

// A link longer than flow_releases.url still ships the release, without the
// link. The delivery used to fail, and so did every redelivery of it.
func TestReleaseKeepsADeployWhoseLinkDoesNotFit(t *testing.T) {
	f := newReleaseFixture(t)
	t0 := time.Date(2026, 12, 1, 10, 0, 0, 0, time.UTC)
	deploy := func(id, pr int64, link string) domain.Release {
		t.Helper()
		f.newTask(fmt.Sprintf("Task %d", pr), pr)
		sha := fmt.Sprintf("sha-%d", id)
		f.deliver("pull_request", ghMergedPullRequestBody(pr, t0, fmt.Sprintf("m%d", pr)))
		f.app.contains[fmt.Sprintf("m%d...%s", pr, sha)] = true
		body := ghProductionStatusBody(9001, id, "production", fmt.Sprintf("v%d", id), sha, true, t0.Add(time.Hour))
		f.deliver("deployment_status", strings.Replace(body, "https://acme.example", link, 1))
		for _, rel := range f.releases(t) {
			if rel.Version == fmt.Sprintf("v%d", id) {
				return rel
			}
		}
		t.Fatalf("deploy %d made no release", id)
		return domain.Release{}
	}
	fits := "https://acme.example/" + strings.Repeat("a", domain.MaxReleaseURLLength-len("https://acme.example/"))
	if rel := deploy(61, 21, fits); rel.URL != fits || len(rel.Tasks) != 1 {
		t.Fatalf("a link that just fits: url of %d characters, %d tasks", len(rel.URL), len(rel.Tasks))
	}
	if rel := deploy(62, 22, fits+"a"); rel.URL != "" || len(rel.Tasks) != 1 {
		t.Fatalf("a link one too long: url %q, %d tasks, want none and 1", rel.URL, len(rel.Tasks))
	}
}

// GitHub closes a delivery after 10 seconds and does not send it again by
// itself, so a first deploy with many merged pull requests must not check them
// one after the other.
func TestReleaseChecksManyPullRequestsWithinGitHubsTimeLimit(t *testing.T) {
	f := newReleaseFixture(t)
	t0 := time.Date(2026, 12, 1, 10, 0, 0, 0, time.UTC)
	for pr := int64(1); pr <= domain.MaxReleaseCandidates; pr++ {
		f.newTask(fmt.Sprintf("Task %d", pr), pr)
		f.deliver("pull_request", ghMergedPullRequestBody(pr, t0, fmt.Sprintf("m%d", pr)))
		f.app.contains[fmt.Sprintf("m%d...sha-many", pr)] = true
	}
	f.app.delay = 300 * time.Millisecond
	started := time.Now()
	f.deliver("deployment_status", ghProductionStatusBody(9001, 71, "production", "v2", "sha-many", true, t0.Add(time.Hour)))
	took := time.Since(started)
	t.Logf("%d pull requests at %s each: answered in %s", domain.MaxReleaseCandidates, f.app.delay, took)
	if took > 10*time.Second {
		t.Fatalf("answered in %s, GitHub waits 10s", took)
	}
	if got := f.releases(t); len(got) != 1 || len(got[0].Tasks) != domain.MaxReleaseCandidates {
		t.Fatalf("releases = %+v, want one with every task", got)
	}
}

// When GitHub does not answer the checks, the delivery still ends in time and
// releases nothing, and the next deploy picks the work up.
func TestReleaseChecksGiveUpOnASlowGitHub(t *testing.T) {
	f := newReleaseFixture(t)
	t0 := time.Date(2026, 12, 1, 10, 0, 0, 0, time.UTC)
	task := f.newTask("Checkout", 31)
	f.deliver("pull_request", ghMergedPullRequestBody(31, t0, "m31"))
	f.app.contains["m31...sha-slow"], f.app.contains["m31...sha-next"] = true, true

	f.app.delay = 12 * time.Second
	started := time.Now()
	f.deliver("deployment_status", ghProductionStatusBody(9001, 81, "production", "v3", "sha-slow", true, t0.Add(time.Hour)))
	if took := time.Since(started); took > 10*time.Second {
		t.Fatalf("answered in %s, GitHub waits 10s", took)
	}
	if v := f.releasedIn(t, task); v != "" {
		t.Fatalf("an unconfirmed pull request was released in %q", v)
	}

	f.app.delay = 0
	f.deliver("deployment_status", ghProductionStatusBody(9001, 82, "production", "v4", "sha-next", true, t0.Add(2*time.Hour)))
	if v := f.releasedIn(t, task); v != "v4" {
		t.Fatalf("after the next deploy: released in %q, want v4", v)
	}
}
