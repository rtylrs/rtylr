package infrastructure

import (
	"context"
	"database/sql"
	"strconv"
	"strings"
	"time"

	"github.com/voxire/onion/internal/modules/flow/workspaces/internal/domain"
	"github.com/voxire/onion/internal/platform/logger"
)

// githubDeploymentRetention is how long a deployment or bot preview row is
// kept after its last change. Hosts add one per push per project, and old
// previews are torn down by then.
const githubDeploymentRetention = 30 * 24 * time.Hour

// applyGitHubDeployments stores the deployments and bot previews a delivery
// carries (T-377), in the delivery's transaction, then drops the delivery's
// deleted comments and the repository's rows untouched for 30 days.
//
// Deliveries can arrive out of order. A GitHub deployment's state never goes
// back from a finished state to building. A bot comment is edited on every
// push (processing, then ready), so it may go back to building, but only an
// edit at least as new as the stored one applies. An empty value never clears
// a stored one. The guarded assignments come before the ones they read.
func applyGitHubDeployments(ctx context.Context, tx *sql.Tx, e domain.GitHubWebhookEffect) error {
	repos := map[int64]bool{}
	for _, d := range e.Deployments {
		repos[d.RepositoryID] = true
		state := d.State
		if state == "" {
			state = domain.DeploymentBuilding
		}
		if _, err := tx.ExecContext(ctx, `INSERT INTO flow_github_deployments
  (business_id, repository_id, external_id, source, sha, ref, pr_number, environment, production, state, url, log_url, source_updated_at)
VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?)
ON DUPLICATE KEY UPDATE
  sha = IF(VALUES(sha) = '', sha, VALUES(sha)),
  ref = IF(VALUES(ref) = '', ref, VALUES(ref)),
  pr_number = IF(VALUES(pr_number) = 0, pr_number, VALUES(pr_number)),
  environment = IF(VALUES(environment) = '', environment, VALUES(environment)),
  production = VALUES(production),
  url = IF(VALUES(url) = '' OR (source = 'comment' AND source_updated_at > VALUES(source_updated_at)), url, VALUES(url)),
  log_url = IF(VALUES(log_url) = '', log_url, VALUES(log_url)),
  state = IF(? = ''
    OR (source = 'comment' AND source_updated_at > VALUES(source_updated_at))
    OR (source <> 'comment' AND state IN ('ready', 'failed', 'inactive') AND VALUES(state) = 'building'),
    state, VALUES(state)),
  source_updated_at = IF(source_updated_at IS NULL OR source_updated_at < VALUES(source_updated_at),
    VALUES(source_updated_at), source_updated_at)`,
			e.BusinessID, d.RepositoryID, d.ExternalID, d.Source, d.SHA, d.Ref, d.PRNumber, d.Environment,
			d.Production, state, d.URL, d.LogURL, d.SourceUpdatedAt, d.State); err != nil {
			return err
		}
	}
	for _, c := range e.DeletedComments {
		repos[c.RepositoryID] = true
		if _, err := tx.ExecContext(ctx, `DELETE FROM flow_github_deployments
 WHERE business_id = ? AND repository_id = ? AND source = 'comment' AND external_id LIKE ?`,
			e.BusinessID, c.RepositoryID, "comment:"+strconv.FormatInt(c.CommentID, 10)+":%"); err != nil {
			return err
		}
	}
	for repo := range repos {
		if _, err := tx.ExecContext(ctx, `DELETE FROM flow_github_deployments
 WHERE business_id = ? AND repository_id = ? AND updated_at < ?`,
			e.BusinessID, repo, e.ReceivedAt.Add(-githubDeploymentRetention)); err != nil {
			return err
		}
	}
	return nil
}

// pullRequestsOfDeployment returns the refs (owner/repo#n) of the pull
// requests a deployment belongs to: by number for a bot comment, else by the
// PR's head commit. Not by branch: a fork PR's branch is often "main", which
// would match the base repository's own deployments.
func (r *Repository) pullRequestsOfDeployment(ctx context.Context, businessID, repositoryID, prNumber int64, sha string) ([]string, error) {
	rows, err := r.pool.QueryContext(ctx, `SELECT repo_full_name, number FROM flow_github_pull_requests
 WHERE business_id = ? AND repository_id = ? AND ((? > 0 AND number = ?) OR (? <> '' AND head_sha = ?))`,
		businessID, repositoryID, prNumber, prNumber, sha, sha)
	if err != nil {
		return nil, err
	}
	defer func() { _ = rows.Close() }()
	var out []string
	for rows.Next() {
		var name string
		var number int64
		if err := rows.Scan(&name, &number); err != nil {
			return nil, err
		}
		out = append(out, pullRequestRef(name, number))
	}
	return out, rows.Err()
}

// readPreviews returns the preview (non-production) deployments of the given
// pull requests in one query, keyed by PR ref: GitHub deployments of the PR's
// head commit, newest per environment, and bot previews on the PR, newest per
// comment and host. Newest first.
func (r *Repository) readPreviews(ctx context.Context, businessID int64, prs []linkedPR) (map[string][]domain.GitHubPreview, error) {
	out := map[string][]domain.GitHubPreview{}
	var conds []string
	args := []any{businessID}
	for _, p := range prs {
		if !p.known {
			continue
		}
		conds = append(conds, "(repository_id = ? AND (pr_number = ? OR (sha <> '' AND sha = ?)))")
		args = append(args, p.repositoryID, p.number, p.headSHA)
	}
	if len(conds) == 0 {
		return out, nil
	}
	rows, err := r.pool.QueryContext(ctx, `SELECT repository_id, pr_number, sha, external_id, environment, url, log_url, state, source, updated_at
  FROM flow_github_deployments
 WHERE business_id = ? AND production = 0 AND (`+strings.Join(conds, " OR ")+`)
 ORDER BY updated_at DESC, id DESC`, args...)
	if err != nil {
		logger.Ctx(ctx).Error("readPreviews failed", logger.Error(err))
		return nil, err
	}
	defer func() { _ = rows.Close() }()
	type row struct {
		repositoryID, prNumber int64
		sha, externalID        string
		preview                domain.GitHubPreview
	}
	var all []row
	for rows.Next() {
		var x row
		if err := rows.Scan(&x.repositoryID, &x.prNumber, &x.sha, &x.externalID, &x.preview.Environment,
			&x.preview.URL, &x.preview.LogURL, &x.preview.State, &x.preview.Source, &x.preview.UpdatedAt); err != nil {
			return nil, err
		}
		all = append(all, x)
	}
	if err := rows.Err(); err != nil {
		return nil, err
	}
	for _, p := range prs {
		if !p.known || out[p.ref] != nil {
			continue
		}
		seen := map[string]bool{}
		list := []domain.GitHubPreview{}
		for _, x := range all {
			ofPR := x.repositoryID == p.repositoryID &&
				(x.prNumber == p.number || (x.sha != "" && x.sha == p.headSHA))
			if !ofPR {
				continue
			}
			key := x.preview.Environment
			if x.preview.Source == domain.DeploymentSourceBot {
				key = x.externalID
			}
			if seen[key] {
				continue
			}
			seen[key] = true
			list = append(list, x.preview)
		}
		out[p.ref] = list
	}
	return out, nil
}
