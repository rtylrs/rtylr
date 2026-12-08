package application

import (
	"context"
	"strconv"
	"time"

	"github.com/voxire/onion/internal/modules/flow/workspaces/internal/domain"
	"github.com/voxire/onion/internal/platform/logger"
)

// ListProjectReleases returns a page of a project's releases with their
// tasks (T-378), newest first, for anyone who may open the project, and the
// total count.
func (s *Service) ListProjectReleases(ctx context.Context, callerID, businessID, projectID int64, limit, offset int64) ([]domain.Release, int64, error) {
	if !s.featureOn(ctx, domain.FeatureReleases, businessID, callerID) {
		return nil, 0, domain.ErrFeatureOff
	}
	if !s.opensProject(ctx, projectID, callerID, businessID) {
		return nil, 0, domain.ErrUnauthorized
	}
	return s.repo.ListProjectReleases(ctx, businessID, projectID, limit, offset)
}

// CreateRelease is "Mark released": project members record that the given
// tasks shipped in a version they name.
func (s *Service) CreateRelease(ctx context.Context, callerID, businessID, projectID int64, version string, taskIDs []int64) (domain.Release, error) {
	if !s.featureOn(ctx, domain.FeatureReleases, businessID, callerID) {
		return domain.Release{}, domain.ErrFeatureOff
	}
	version, err := domain.NormalizeReleaseVersion(version)
	if err != nil {
		return domain.Release{}, err
	}
	if err := s.RequireProjectRole(ctx, projectID, callerID, businessID, domain.FlowRoleMember); err != nil {
		return domain.Release{}, err
	}
	rel, err := s.repo.CreateManualRelease(ctx, businessID, projectID, callerID, version, taskIDs)
	if err != nil {
		return domain.Release{}, err
	}
	defer invalidateWorkspacesScope(ctx, businessID)
	// Open boards subscribe per task and project, so each released task
	// publishes its own update for the new badge.
	for _, task := range rel.Tasks {
		publishTaskUpdated(task.ID, projectID, callerID)
	}
	return rel, nil
}

// DeleteRelease undoes a release: its tasks are unreleased and can ship in a
// later one. Project members may undo, as they may mark released.
func (s *Service) DeleteRelease(ctx context.Context, callerID, businessID, releaseID int64) error {
	if !s.featureOn(ctx, domain.FeatureReleases, businessID, callerID) {
		return domain.ErrFeatureOff
	}
	projectID, err := s.repo.ReleaseProjectID(ctx, businessID, releaseID)
	if err != nil {
		return err
	}
	if err := s.RequireProjectRole(ctx, projectID, callerID, businessID, domain.FlowRoleMember); err != nil {
		return err
	}
	tasks, err := s.repo.DeleteRelease(ctx, businessID, releaseID)
	if err != nil {
		return err
	}
	defer invalidateWorkspacesScope(ctx, businessID)
	for _, task := range tasks {
		publishTaskUpdated(task.ID, task.ProjectID, callerID)
	}
	return nil
}

// attachTaskReleases fills ReleasedVersion and ReleasedAt on a page of tasks
// of one business.
func (s *Service) attachTaskReleases(ctx context.Context, tasks []domain.Task) error {
	if len(tasks) == 0 {
		return nil
	}
	return s.repo.AttachTaskReleases(ctx, tasks[0].BusinessID, tasks)
}

// pullRequestsShippedBy returns the numbers of the repository's merged pull
// requests with unreleased tasks that a deploy or tag shipped: merged before
// it started, and, when the GitHub App is configured, with their merge commit
// contained in what shipped. A rollback, a redeploy of an older commit or a
// hotfix branch then releases only what it really contains. A PR GitHub
// cannot confirm is left for the next deploy rather than stamped wrongly.
func (s *Service) pullRequestsShippedBy(ctx context.Context, inst domain.GitHubInstallation, repositoryID int64, repoFullName, head string, startedAt time.Time) ([]int64, error) {
	candidates, err := s.repo.UnreleasedMergedPullRequests(ctx, inst.BusinessID, repositoryID, startedAt, domain.MaxReleaseCandidates)
	if err != nil {
		return nil, err
	}
	var shipped []int64
	for _, pr := range candidates {
		if !s.githubConfigured() || repoFullName == "" {
			shipped = append(shipped, pr.Number)
			continue
		}
		if pr.MergeCommitSHA == "" {
			continue
		}
		contains, err := s.github.app.CommitContains(ctx, inst.InstallationID, repoFullName, pr.MergeCommitSHA, head)
		if err != nil {
			logger.Ctx(ctx).Warn("could not check a pull request against a deploy",
				logger.String("pr", strconv.FormatInt(pr.Number, 10)), logger.Error(err))
			continue
		}
		if contains {
			shipped = append(shipped, pr.Number)
		}
	}
	return shipped, nil
}
