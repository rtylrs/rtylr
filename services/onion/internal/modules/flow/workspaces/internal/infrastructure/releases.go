package infrastructure

import (
	"context"
	"database/sql"
	"errors"
	"sort"
	"strconv"
	"strings"
	"time"

	"github.com/voxire/onion/internal/modules/flow/workspaces/internal/domain"
	"github.com/voxire/onion/internal/platform/logger"
)

// Releases (T-378). A task is released once: flow_release_tasks is unique on
// (business_id, task_id), so the first release that includes it keeps it.

// applyGitHubReleases records, for every project that picked the repository,
// a release of the tasks linked to the pull requests the deploy or tag
// shipped (rel.PRNumbers) that no release has yet. The project's repository
// rows are locked first, so two deploys processed at once take turns. A
// release that already exists (a redelivery or a second success of the same
// deploy) is never appended to, and a release left with no task is not kept.
func applyGitHubReleases(ctx context.Context, tx *sql.Tx, e domain.GitHubWebhookEffect) error {
	for _, rel := range e.Releases {
		if len(rel.PRNumbers) == 0 {
			continue
		}
		projectIDs, err := queryInt64s(ctx, tx, `SELECT project_id FROM flow_project_repositories
 WHERE business_id = ? AND repository_id = ? ORDER BY project_id FOR UPDATE`, e.BusinessID, rel.RepositoryID)
		if err != nil {
			return err
		}
		prs, prArgs := int64Placeholders(rel.PRNumbers)
		for _, projectID := range projectIDs {
			exists, err := queryInt64s(ctx, tx, `SELECT id FROM flow_releases
 WHERE business_id = ? AND project_id = ? AND external_id = ?`, e.BusinessID, projectID, rel.ExternalID)
			if err != nil {
				return err
			}
			if len(exists) > 0 {
				continue
			}
			args := append([]any{e.BusinessID, domain.LinkKindGitHubPR, projectID, rel.RepositoryID, rel.ReleasedAt}, prArgs...)
			taskIDs, err := queryInt64s(ctx, tx, `SELECT DISTINCT t.id FROM flow_task_links l
  JOIN flow_tasks t ON t.id = l.task_id AND t.business_id = l.business_id
  JOIN flow_github_pull_requests gpr
    ON gpr.business_id = l.business_id AND CONCAT(gpr.repo_full_name, '#', gpr.number) = l.ref
  LEFT JOIN flow_release_tasks rt ON rt.business_id = t.business_id AND rt.task_id = t.id
 WHERE l.business_id = ? AND l.kind = ? AND t.project_id = ? AND gpr.repository_id = ?
   AND gpr.state = 'merged' AND gpr.merged_at IS NOT NULL AND gpr.merged_at <= ?
   AND gpr.number IN (`+prs+`) AND rt.task_id IS NULL
 ORDER BY t.id`, args...)
			if err != nil {
				return err
			}
			if len(taskIDs) == 0 {
				continue
			}
			res, err := tx.ExecContext(ctx, `INSERT INTO flow_releases
  (business_id, project_id, version, source, external_id, environment, url, released_at)
VALUES (?, ?, ?, ?, ?, ?, ?, ?)`,
				e.BusinessID, projectID, rel.Version, rel.Source, rel.ExternalID, rel.Environment, rel.URL, rel.ReleasedAt)
			if err != nil {
				return err
			}
			releaseID, err := res.LastInsertId()
			if err != nil {
				return err
			}
			if _, err := insertReleaseTasks(ctx, tx, e.BusinessID, releaseID, taskIDs); err != nil {
				return err
			}
		}
	}
	return nil
}

// insertReleaseTasks adds the tasks to the release in one statement, in id
// order so concurrent releases lock rows in the same order. A task another
// release already holds is skipped; a release left with none is deleted, and
// the count added is returned.
func insertReleaseTasks(ctx context.Context, tx *sql.Tx, businessID, releaseID int64, taskIDs []int64) (int64, error) {
	ids := append([]int64(nil), taskIDs...)
	sort.Slice(ids, func(i, j int) bool { return ids[i] < ids[j] })
	values := make([]string, 0, len(ids))
	args := make([]any, 0, 3*len(ids))
	for _, id := range ids {
		values = append(values, "(?, ?, ?)")
		args = append(args, releaseID, businessID, id)
	}
	res, err := tx.ExecContext(ctx, `INSERT IGNORE INTO flow_release_tasks (release_id, business_id, task_id) VALUES `+
		strings.Join(values, ", "), args...)
	if err != nil {
		return 0, err
	}
	added, err := res.RowsAffected()
	if err != nil {
		return 0, err
	}
	if added == 0 {
		_, err = tx.ExecContext(ctx, `DELETE FROM flow_releases WHERE id = ? AND business_id = ?`, releaseID, businessID)
	}
	return added, err
}

// UnreleasedMergedPullRequests returns up to limit merged pull requests of the
// repository, merged no later than mergedBefore, with a linked task in a
// project that picked the repository and that no release has shipped. Newest
// merges first.
func (r *Repository) UnreleasedMergedPullRequests(ctx context.Context, businessID, repositoryID int64, mergedBefore time.Time, limit int) ([]domain.MergedPullRequest, error) {
	rows, err := r.pool.QueryContext(ctx, `SELECT DISTINCT gpr.number, gpr.merge_commit_sha, gpr.merged_at
  FROM flow_github_pull_requests gpr
  JOIN flow_task_links l
    ON l.business_id = gpr.business_id AND l.kind = ? AND l.ref = CONCAT(gpr.repo_full_name, '#', gpr.number)
  JOIN flow_tasks t ON t.id = l.task_id AND t.business_id = l.business_id
  JOIN flow_project_repositories pr
    ON pr.business_id = t.business_id AND pr.project_id = t.project_id AND pr.repository_id = gpr.repository_id
  LEFT JOIN flow_release_tasks rt ON rt.business_id = t.business_id AND rt.task_id = t.id
 WHERE gpr.business_id = ? AND gpr.repository_id = ? AND gpr.state = 'merged'
   AND gpr.merged_at IS NOT NULL AND gpr.merged_at <= ? AND rt.task_id IS NULL
 ORDER BY gpr.merged_at DESC
 LIMIT ?`, domain.LinkKindGitHubPR, businessID, repositoryID, mergedBefore, limit)
	if err != nil {
		return nil, err
	}
	defer func() { _ = rows.Close() }()
	var out []domain.MergedPullRequest
	for rows.Next() {
		var pr domain.MergedPullRequest
		var merged time.Time
		if err := rows.Scan(&pr.Number, &pr.MergeCommitSHA, &merged); err != nil {
			return nil, err
		}
		out = append(out, pr)
	}
	return out, rows.Err()
}

type rowQuerier interface {
	QueryContext(ctx context.Context, query string, args ...any) (*sql.Rows, error)
}

func queryInt64s(ctx context.Context, q rowQuerier, query string, args ...any) ([]int64, error) {
	rows, err := q.QueryContext(ctx, query, args...)
	if err != nil {
		return nil, err
	}
	defer func() { _ = rows.Close() }()
	var out []int64
	for rows.Next() {
		var id int64
		if err := rows.Scan(&id); err != nil {
			return nil, err
		}
		out = append(out, id)
	}
	return out, rows.Err()
}

// tasksReleasedBy returns the tasks the delivery's releases shipped, so their
// open screens show the new badge.
func (r *Repository) tasksReleasedBy(ctx context.Context, e domain.GitHubWebhookEffect) ([]domain.Task, error) {
	if len(e.Releases) == 0 {
		return nil, nil
	}
	ids := make([]any, 0, len(e.Releases)+1)
	ids = append(ids, e.BusinessID)
	for _, rel := range e.Releases {
		ids = append(ids, rel.ExternalID)
	}
	rows, err := r.pool.QueryContext(ctx, `SELECT DISTINCT t.id, t.project_id FROM flow_releases rel
  JOIN flow_release_tasks rt ON rt.release_id = rel.id
  JOIN flow_tasks t ON t.id = rt.task_id AND t.business_id = rel.business_id
 WHERE rel.business_id = ? AND rel.external_id IN (`+placeholders(len(e.Releases))+`)`, ids...)
	if err != nil {
		return nil, err
	}
	defer func() { _ = rows.Close() }()
	var out []domain.Task
	for rows.Next() {
		var t domain.Task
		if err := rows.Scan(&t.ID, &t.ProjectID); err != nil {
			return nil, err
		}
		out = append(out, t)
	}
	return out, rows.Err()
}

func placeholders(n int) string {
	p, _ := int64Placeholders(make([]int64, n))
	return p
}

// ListProjectReleases returns a project's releases, newest first, each with
// its tasks and their linked pull requests.
func (r *Repository) ListProjectReleases(ctx context.Context, businessID, projectID, limit, offset int64) ([]domain.Release, int64, error) {
	var total int64
	if err := r.pool.QueryRowContext(ctx, `SELECT COUNT(*) FROM flow_releases WHERE business_id = ? AND project_id = ?`,
		businessID, projectID).Scan(&total); err != nil {
		return nil, 0, err
	}
	// The changelog texts are read when one is opened, not with the list.
	rows, err := r.pool.QueryContext(ctx, `SELECT id, project_id, version, source, environment, url, released_at, created_by,
       changelog_updated_at
  FROM flow_releases WHERE business_id = ? AND project_id = ?
 ORDER BY released_at DESC, id DESC
 LIMIT ? OFFSET ?`, businessID, projectID, limit, offset)
	if err != nil {
		logger.Ctx(ctx).Error("ListProjectReleases failed", logger.Error(err))
		return nil, 0, err
	}
	var releases []domain.Release
	index := map[int64]int{}
	for rows.Next() {
		var rel domain.Release
		var changelogAt sql.NullTime
		if err := rows.Scan(&rel.ID, &rel.ProjectID, &rel.Version, &rel.Source, &rel.Environment, &rel.URL,
			&rel.ReleasedAt, &rel.CreatedBy, &changelogAt); err != nil {
			_ = rows.Close()
			return nil, 0, err
		}
		if changelogAt.Valid {
			at := changelogAt.Time
			rel.ChangelogUpdatedAt = &at
		}
		index[rel.ID] = len(releases)
		releases = append(releases, rel)
	}
	_ = rows.Close()
	if err := rows.Err(); err != nil || len(releases) == 0 {
		return releases, total, err
	}
	taskRows, err := r.pool.QueryContext(ctx, `SELECT rt.release_id, t.id, t.title, t.task_type, rt.internal_only
  FROM flow_release_tasks rt
  JOIN flow_releases rel ON rel.id = rt.release_id
  JOIN flow_tasks t ON t.id = rt.task_id AND t.business_id = rt.business_id
 WHERE rel.business_id = ? AND rt.release_id IN (`+placeholders(len(releases))+`)
 ORDER BY t.id`, append([]any{businessID}, releaseIDsOf(releases)...)...)
	if err != nil {
		return nil, 0, err
	}
	defer func() { _ = taskRows.Close() }()
	taskAt := map[int64][2]int{}
	var taskIDs []int64
	for taskRows.Next() {
		var releaseID int64
		var task domain.ReleaseTask
		if err := taskRows.Scan(&releaseID, &task.ID, &task.Title, &task.TaskType, &task.InternalOnly); err != nil {
			return nil, 0, err
		}
		task.Identifier = "T-" + strconv.FormatInt(task.ID, 10)
		i := index[releaseID]
		taskAt[task.ID] = [2]int{i, len(releases[i].Tasks)}
		releases[i].Tasks = append(releases[i].Tasks, task)
		taskIDs = append(taskIDs, task.ID)
	}
	if err := taskRows.Err(); err != nil {
		return nil, 0, err
	}
	if len(taskIDs) == 0 {
		return releases, total, nil
	}
	prs, err := r.readLinkedPullRequests(ctx, businessID, taskIDs)
	if err != nil {
		return nil, 0, err
	}
	for _, p := range prs {
		at, ok := taskAt[p.taskID]
		if !ok {
			continue
		}
		task := &releases[at[0]].Tasks[at[1]]
		task.PullRequests = append(task.PullRequests, domain.ReleasePullRequest{Ref: p.ref, URL: p.url})
	}
	return releases, total, nil
}

// CreateManualRelease records "Mark released": the given tasks of the
// project that no release has shipped yet. Tasks of other projects, other
// businesses or already released are skipped.
func (r *Repository) CreateManualRelease(ctx context.Context, businessID, projectID, callerID int64, version string, taskIDs []int64) (domain.Release, error) {
	if len(taskIDs) == 0 {
		return domain.Release{}, domain.ErrReleaseHasNoTasks
	}
	tx, err := r.pool.BeginTx(ctx, nil)
	if err != nil {
		return domain.Release{}, err
	}
	defer func() { _ = tx.Rollback() }()
	ph, ids := int64Placeholders(taskIDs)
	args := append([]any{businessID, projectID}, ids...)
	eligible, err := queryInt64s(ctx, tx, `SELECT t.id FROM flow_tasks t
  LEFT JOIN flow_release_tasks rt ON rt.business_id = t.business_id AND rt.task_id = t.id
 WHERE t.business_id = ? AND t.project_id = ? AND t.id IN (`+ph+`) AND rt.task_id IS NULL
 FOR UPDATE`, args...)
	if err != nil {
		return domain.Release{}, err
	}
	if len(eligible) == 0 {
		return domain.Release{}, domain.ErrReleaseHasNoTasks
	}
	now := time.Now().UTC().Truncate(time.Second)
	res, err := tx.ExecContext(ctx, `INSERT INTO flow_releases
  (business_id, project_id, version, source, external_id, released_at, created_by)
VALUES (?, ?, ?, ?, NULL, ?, ?)`, businessID, projectID, version, domain.ReleaseSourceManual, now, callerID)
	if err != nil {
		return domain.Release{}, err
	}
	releaseID, err := res.LastInsertId()
	if err != nil {
		return domain.Release{}, err
	}
	if _, err := insertReleaseTasks(ctx, tx, businessID, releaseID, eligible); err != nil {
		return domain.Release{}, err
	}
	if err := tx.Commit(); err != nil {
		return domain.Release{}, err
	}
	rel := domain.Release{
		ID: releaseID, ProjectID: projectID, Version: version, Source: domain.ReleaseSourceManual,
		ReleasedAt: now, CreatedBy: callerID,
	}
	for _, id := range eligible {
		rel.Tasks = append(rel.Tasks, domain.ReleaseTask{ID: id})
	}
	return rel, nil
}

// AttachTaskReleases fills ReleasedVersion and ReleasedAt on a page of tasks.
func (r *Repository) AttachTaskReleases(ctx context.Context, businessID int64, tasks []domain.Task) error {
	if len(tasks) == 0 {
		return nil
	}
	ids := make([]int64, len(tasks))
	for i := range tasks {
		ids[i] = tasks[i].ID
	}
	ph, args := int64Placeholders(ids)
	rows, err := r.pool.QueryContext(ctx, `SELECT rt.task_id, rel.version, rel.released_at
  FROM flow_release_tasks rt JOIN flow_releases rel ON rel.id = rt.release_id
 WHERE rt.business_id = ? AND rt.task_id IN (`+ph+`)`, append([]any{businessID}, args...)...)
	if err != nil {
		logger.Ctx(ctx).Error("AttachTaskReleases failed", logger.Error(err))
		return err
	}
	defer func() { _ = rows.Close() }()
	type shipped struct {
		version string
		at      time.Time
	}
	byTask := map[int64]shipped{}
	for rows.Next() {
		var id int64
		var s shipped
		if err := rows.Scan(&id, &s.version, &s.at); err != nil {
			return err
		}
		byTask[id] = s
	}
	if err := rows.Err(); err != nil {
		return err
	}
	for i := range tasks {
		if s, ok := byTask[tasks[i].ID]; ok {
			at := s.at
			tasks[i].ReleasedVersion, tasks[i].ReleasedAt = s.version, &at
		}
	}
	return nil
}

// ReleaseProjectID returns the project of a release of the business.
func (r *Repository) ReleaseProjectID(ctx context.Context, businessID, releaseID int64) (int64, error) {
	var projectID int64
	err := r.pool.QueryRowContext(ctx, `SELECT project_id FROM flow_releases WHERE business_id = ? AND id = ?`,
		businessID, releaseID).Scan(&projectID)
	if errors.Is(err, sql.ErrNoRows) {
		return 0, domain.ErrReleaseNotFound
	}
	return projectID, err
}

// DeleteRelease undoes a release: its tasks are unreleased (and can ship in
// a later one), and the release is gone. It returns the tasks it held so
// their open screens can refresh.
func (r *Repository) DeleteRelease(ctx context.Context, businessID, releaseID int64) ([]domain.Task, error) {
	tx, err := r.pool.BeginTx(ctx, nil)
	if err != nil {
		return nil, err
	}
	defer func() { _ = tx.Rollback() }()
	rows, err := tx.QueryContext(ctx, `SELECT t.id, t.project_id FROM flow_release_tasks rt
  JOIN flow_tasks t ON t.id = rt.task_id AND t.business_id = rt.business_id
 WHERE rt.business_id = ? AND rt.release_id = ? ORDER BY t.id FOR UPDATE`, businessID, releaseID)
	if err != nil {
		return nil, err
	}
	var tasks []domain.Task
	for rows.Next() {
		var t domain.Task
		if err := rows.Scan(&t.ID, &t.ProjectID); err != nil {
			_ = rows.Close()
			return nil, err
		}
		tasks = append(tasks, t)
	}
	_ = rows.Close()
	if err := rows.Err(); err != nil {
		return nil, err
	}
	if _, err := tx.ExecContext(ctx, `DELETE FROM flow_release_tasks WHERE business_id = ? AND release_id = ?`, businessID, releaseID); err != nil {
		return nil, err
	}
	res, err := tx.ExecContext(ctx, `DELETE FROM flow_releases WHERE business_id = ? AND id = ?`, businessID, releaseID)
	if err != nil {
		return nil, err
	}
	if n, err := res.RowsAffected(); err != nil || n == 0 {
		if err == nil {
			err = domain.ErrReleaseNotFound
		}
		return nil, err
	}
	return tasks, tx.Commit()
}

func releaseIDsOf(releases []domain.Release) []any {
	ids := make([]any, len(releases))
	for i, rel := range releases {
		ids[i] = rel.ID
	}
	return ids
}

// SaveReleaseChangelog stores a release's edited changelogs.
func (r *Repository) SaveReleaseChangelog(ctx context.Context, businessID, releaseID int64, internal, client, language string) error {
	_, err := r.pool.ExecContext(ctx, `UPDATE flow_releases
   SET changelog_internal = ?, changelog_client = ?, changelog_language = ?, changelog_updated_at = UTC_TIMESTAMP()
 WHERE business_id = ? AND id = ?`, internal, client, language, businessID, releaseID)
	return err
}

// SetReleaseTaskInternal marks a task of a release internal only, or not.
func (r *Repository) SetReleaseTaskInternal(ctx context.Context, businessID, releaseID, taskID int64, internal bool) error {
	var found int
	err := r.pool.QueryRowContext(ctx, `SELECT 1 FROM flow_release_tasks
 WHERE business_id = ? AND release_id = ? AND task_id = ?`, businessID, releaseID, taskID).Scan(&found)
	if errors.Is(err, sql.ErrNoRows) {
		return domain.ErrReleaseNotFound
	}
	if err != nil {
		return err
	}
	_, err = r.pool.ExecContext(ctx, `UPDATE flow_release_tasks SET internal_only = ?
 WHERE business_id = ? AND release_id = ? AND task_id = ?`, internal, businessID, releaseID, taskID)
	return err
}

// ReleaseChangelog reads a release's saved changelog and its project.
func (r *Repository) ReleaseChangelog(ctx context.Context, businessID, releaseID int64) (domain.ReleaseChangelog, error) {
	var cl domain.ReleaseChangelog
	var at sql.NullTime
	err := r.pool.QueryRowContext(ctx, `SELECT project_id, COALESCE(changelog_internal, ''), COALESCE(changelog_client, ''),
       changelog_language, changelog_updated_at
  FROM flow_releases WHERE business_id = ? AND id = ?`, businessID, releaseID).
		Scan(&cl.ProjectID, &cl.Internal, &cl.Client, &cl.Language, &at)
	if errors.Is(err, sql.ErrNoRows) {
		return domain.ReleaseChangelog{}, domain.ErrReleaseNotFound
	}
	if at.Valid {
		t := at.Time
		cl.UpdatedAt = &t
	}
	return cl, err
}
