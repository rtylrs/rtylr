package infrastructure

import (
	"context"
	"database/sql"
	"time"

	"github.com/voxire/onion/internal/modules/flow/workspaces/internal/domain"
	"github.com/voxire/onion/internal/platform/logger"
)

// applyGitHubDeployments stores the deployments and bot previews a delivery
// carries (T-377), in the delivery's transaction. Deliveries can arrive out
// of order, so a late "building" never undoes a finished deployment, and an
// empty value never clears a stored one. state is assigned last because
// MySQL applies the assignments left to right and the guards read it.
func applyGitHubDeployments(ctx context.Context, tx *sql.Tx, e domain.GitHubWebhookEffect) error {
	for _, d := range e.Deployments {
		state := d.State
		if state == "" {
			state = domain.DeploymentBuilding
		}
		if _, err := tx.ExecContext(ctx, `INSERT INTO flow_github_deployments
  (business_id, repository_id, external_id, source, sha, ref, pr_number, environment, production, state, url, log_url)
VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?)
ON DUPLICATE KEY UPDATE
  sha = IF(VALUES(sha) = '', sha, VALUES(sha)),
  ref = IF(VALUES(ref) = '', ref, VALUES(ref)),
  pr_number = IF(VALUES(pr_number) = 0, pr_number, VALUES(pr_number)),
  environment = IF(VALUES(environment) = '', environment, VALUES(environment)),
  production = VALUES(production),
  url = IF(VALUES(url) = '', url, VALUES(url)),
  log_url = IF(VALUES(log_url) = '', log_url, VALUES(log_url)),
  state = IF(? = '' OR (state IN ('ready', 'failed', 'inactive') AND VALUES(state) = 'building'), state, VALUES(state))`,
			e.BusinessID, d.RepositoryID, d.ExternalID, d.Source, d.SHA, d.Ref, d.PRNumber, d.Environment,
			d.Production, state, d.URL, d.LogURL, d.State); err != nil {
			return err
		}
	}
	return nil
}

// pullRequestsOfDeployment returns the refs (owner/repo#n) of the pull
// requests a deployment belongs to: by number for a bot comment, else by the
// PR's head commit or branch.
func (r *Repository) pullRequestsOfDeployment(ctx context.Context, businessID int64, d domain.GitHubDeploymentUpdate) ([]string, error) {
	rows, err := r.pool.QueryContext(ctx, `SELECT repo_full_name, number FROM flow_github_pull_requests
 WHERE business_id = ? AND repository_id = ?
   AND ((? > 0 AND number = ?) OR (? <> '' AND head_sha = ?) OR (? <> '' AND head_ref = ?))`,
		businessID, d.RepositoryID, d.PRNumber, d.PRNumber, d.SHA, d.SHA, d.Ref, d.Ref)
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

// readPreviews returns a pull request's preview (non-production) deployments:
// the newest per environment, newest first. A GitHub deployment belongs to
// the PR through its current head commit or its branch, so a superseded
// commit's previews drop out once a newer one exists for the environment.
func (r *Repository) readPreviews(ctx context.Context, businessID int64, p linkedPR) ([]domain.GitHubPreview, error) {
	rows, err := r.pool.QueryContext(ctx, `SELECT environment, url, log_url, state, source, updated_at
  FROM flow_github_deployments
 WHERE business_id = ? AND repository_id = ? AND production = 0
   AND (pr_number = ? OR (sha <> '' AND sha = ?) OR (ref <> '' AND ref = ?))
 ORDER BY updated_at DESC, id DESC`,
		businessID, p.repositoryID, p.number, p.headSHA, p.headRef)
	if err != nil {
		logger.Ctx(ctx).Error("readPreviews failed", logger.Error(err))
		return nil, err
	}
	defer func() { _ = rows.Close() }()
	var out []domain.GitHubPreview
	seen := map[string]bool{}
	for rows.Next() {
		var v domain.GitHubPreview
		var updated time.Time
		if err := rows.Scan(&v.Environment, &v.URL, &v.LogURL, &v.State, &v.Source, &updated); err != nil {
			return nil, err
		}
		if seen[v.Environment] {
			continue
		}
		seen[v.Environment] = true
		v.UpdatedAt = updated
		out = append(out, v)
	}
	return out, rows.Err()
}
