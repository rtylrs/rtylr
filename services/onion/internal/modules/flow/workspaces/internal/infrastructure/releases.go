package infrastructure

import (
	"context"
	"database/sql"
	"strconv"
	"time"

	"github.com/voxire/onion/internal/modules/flow/workspaces/internal/domain"
	"github.com/voxire/onion/internal/platform/logger"
)

// Releases (T-378). A task is released once: flow_release_tasks is unique on
// (business_id, task_id), so the first release that includes it keeps it.

// unreleasedMergedTasksSQL lists a project's tasks linked to a merged pull
// request of one repository that no release has shipped yet.
const unreleasedMergedTasksSQL = `SELECT DISTINCT t.id FROM flow_task_links l
  JOIN flow_tasks t ON t.id = l.task_id AND t.business_id = l.business_id
  JOIN flow_github_pull_requests gpr
    ON gpr.business_id = l.business_id AND CONCAT(gpr.repo_full_name, '#', gpr.number) = l.ref
  LEFT JOIN flow_release_tasks rt ON rt.business_id = t.business_id AND rt.task_id = t.id
 WHERE l.business_id = ? AND l.kind = ? AND t.project_id = ? AND gpr.repository_id = ?
   AND gpr.state = 'merged' AND rt.task_id IS NULL`

// applyGitHubReleases records, for every project that picked the repository,
// a release of the project's merged and not yet released work. A production
// deploy or tag with nothing new to ship records nothing, so repeated deploys
// do not fill the Releases view with empty entries.
func applyGitHubReleases(ctx context.Context, tx *sql.Tx, e domain.GitHubWebhookEffect) error {
	for _, rel := range e.Releases {
		projectIDs, err := queryInt64s(ctx, tx, `SELECT project_id FROM flow_project_repositories
 WHERE business_id = ? AND repository_id = ?`, e.BusinessID, rel.RepositoryID)
		if err != nil {
			return err
		}
		for _, projectID := range projectIDs {
			taskIDs, err := queryInt64s(ctx, tx, unreleasedMergedTasksSQL,
				e.BusinessID, domain.LinkKindGitHubPR, projectID, rel.RepositoryID)
			if err != nil {
				return err
			}
			if len(taskIDs) == 0 {
				continue
			}
			if _, err := tx.ExecContext(ctx, `INSERT IGNORE INTO flow_releases
  (business_id, project_id, version, source, external_id, environment, url, released_at)
VALUES (?, ?, ?, ?, ?, ?, ?, ?)`,
				e.BusinessID, projectID, rel.Version, rel.Source, rel.ExternalID, rel.Environment, rel.URL, rel.ReleasedAt); err != nil {
				return err
			}
			var releaseID int64
			if err := tx.QueryRowContext(ctx, `SELECT id FROM flow_releases
 WHERE business_id = ? AND project_id = ? AND external_id = ?`, e.BusinessID, projectID, rel.ExternalID).Scan(&releaseID); err != nil {
				return err
			}
			if err := insertReleaseTasks(ctx, tx, e.BusinessID, releaseID, taskIDs); err != nil {
				return err
			}
		}
	}
	return nil
}

func insertReleaseTasks(ctx context.Context, tx *sql.Tx, businessID, releaseID int64, taskIDs []int64) error {
	for _, taskID := range taskIDs {
		if _, err := tx.ExecContext(ctx, `INSERT IGNORE INTO flow_release_tasks (release_id, business_id, task_id)
VALUES (?, ?, ?)`, releaseID, businessID, taskID); err != nil {
			return err
		}
	}
	return nil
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
func (r *Repository) ListProjectReleases(ctx context.Context, businessID, projectID int64) ([]domain.Release, error) {
	rows, err := r.pool.QueryContext(ctx, `SELECT id, project_id, version, source, environment, url, released_at, created_by
  FROM flow_releases WHERE business_id = ? AND project_id = ?
 ORDER BY released_at DESC, id DESC`, businessID, projectID)
	if err != nil {
		logger.Ctx(ctx).Error("ListProjectReleases failed", logger.Error(err))
		return nil, err
	}
	var releases []domain.Release
	index := map[int64]int{}
	for rows.Next() {
		var rel domain.Release
		if err := rows.Scan(&rel.ID, &rel.ProjectID, &rel.Version, &rel.Source, &rel.Environment, &rel.URL,
			&rel.ReleasedAt, &rel.CreatedBy); err != nil {
			_ = rows.Close()
			return nil, err
		}
		index[rel.ID] = len(releases)
		releases = append(releases, rel)
	}
	_ = rows.Close()
	if err := rows.Err(); err != nil || len(releases) == 0 {
		return releases, err
	}
	taskRows, err := r.pool.QueryContext(ctx, `SELECT rt.release_id, t.id, t.title, t.task_type
  FROM flow_release_tasks rt
  JOIN flow_releases rel ON rel.id = rt.release_id
  JOIN flow_tasks t ON t.id = rt.task_id AND t.business_id = rt.business_id
 WHERE rel.business_id = ? AND rel.project_id = ?
 ORDER BY t.id`, businessID, projectID)
	if err != nil {
		return nil, err
	}
	defer func() { _ = taskRows.Close() }()
	taskAt := map[int64][2]int{}
	var taskIDs []int64
	for taskRows.Next() {
		var releaseID int64
		var task domain.ReleaseTask
		if err := taskRows.Scan(&releaseID, &task.ID, &task.Title, &task.TaskType); err != nil {
			return nil, err
		}
		task.Identifier = "T-" + strconv.FormatInt(task.ID, 10)
		i := index[releaseID]
		taskAt[task.ID] = [2]int{i, len(releases[i].Tasks)}
		releases[i].Tasks = append(releases[i].Tasks, task)
		taskIDs = append(taskIDs, task.ID)
	}
	if err := taskRows.Err(); err != nil {
		return nil, err
	}
	if len(taskIDs) == 0 {
		return releases, nil
	}
	prs, err := r.readLinkedPullRequests(ctx, businessID, taskIDs)
	if err != nil {
		return nil, err
	}
	for _, p := range prs {
		at, ok := taskAt[p.taskID]
		if !ok {
			continue
		}
		task := &releases[at[0]].Tasks[at[1]]
		task.PullRequests = append(task.PullRequests, domain.ReleasePullRequest{Ref: p.ref, URL: p.url})
	}
	return releases, nil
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
	if err := insertReleaseTasks(ctx, tx, businessID, releaseID, eligible); err != nil {
		return domain.Release{}, err
	}
	if err := tx.Commit(); err != nil {
		return domain.Release{}, err
	}
	return domain.Release{
		ID: releaseID, ProjectID: projectID, Version: version, Source: domain.ReleaseSourceManual,
		ReleasedAt: now, CreatedBy: callerID,
	}, nil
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
