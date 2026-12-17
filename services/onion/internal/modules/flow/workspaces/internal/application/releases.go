package application

import (
	"context"
	"fmt"
	"strconv"
	"time"

	"golang.org/x/sync/errgroup"

	"github.com/voxire/onion/internal/modules/flow/workspaces/internal/domain"
	"github.com/voxire/onion/internal/platform/logger"
	"github.com/voxire/onion/internal/platform/wsbus"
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
	if _, err := s.requireReleaseMember(ctx, callerID, businessID, releaseID); err != nil {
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
// cannot confirm in time is left for the next deploy rather than stamped
// wrongly.
func (s *Service) pullRequestsShippedBy(ctx context.Context, inst domain.GitHubInstallation, repositoryID int64, repoFullName, head string, startedAt time.Time) ([]int64, error) {
	candidates, err := s.repo.UnreleasedMergedPullRequests(ctx, inst.BusinessID, repositoryID, startedAt, domain.MaxReleaseCandidates)
	if err != nil {
		return nil, err
	}
	contained := make([]bool, len(candidates))
	if !s.githubConfigured() || repoFullName == "" {
		for i := range contained {
			contained[i] = true
		}
	} else {
		checkCtx, cancel := context.WithTimeout(ctx, domain.ReleaseCheckBudget)
		defer cancel()
		var checks errgroup.Group
		checks.SetLimit(domain.ReleaseCheckConcurrency)
		for i, pr := range candidates {
			if pr.MergeCommitSHA == "" {
				continue
			}
			checks.Go(func() error {
				contains, err := s.github.app.CommitContains(checkCtx, inst.InstallationID, repoFullName, pr.MergeCommitSHA, head)
				if err != nil {
					logger.Ctx(ctx).Warn("could not check a pull request against a deploy",
						logger.String("pr", strconv.FormatInt(pr.Number, 10)), logger.Error(err))
					return nil
				}
				contained[i] = contains
				return nil
			})
		}
		_ = checks.Wait()
	}
	var shipped []int64
	for i, pr := range candidates {
		if contained[i] {
			shipped = append(shipped, pr.Number)
		}
	}
	return shipped, nil
}

// changelogOn is the changelog's switch. A changelog belongs to a release, so
// releases must be on too.
func (s *Service) changelogOn(ctx context.Context, businessID, callerID int64) bool {
	return s.featureOn(ctx, domain.FeatureReleases, businessID, callerID) &&
		s.featureOn(ctx, domain.FeatureChangelog, businessID, callerID)
}

// ReleaseChangelog returns a release's saved changelog (T-382). Anyone who may
// open the project reads the client version. The internal version can hold
// hand-written team notes, so only project members and above read it.
func (s *Service) ReleaseChangelog(ctx context.Context, callerID, businessID, releaseID int64) (domain.ReleaseChangelog, error) {
	if !s.changelogOn(ctx, businessID, callerID) {
		return domain.ReleaseChangelog{}, domain.ErrFeatureOff
	}
	cl, err := s.repo.ReleaseChangelog(ctx, businessID, releaseID)
	if err != nil {
		return domain.ReleaseChangelog{}, err
	}
	if !s.opensProject(ctx, cl.ProjectID, callerID, businessID) {
		return domain.ReleaseChangelog{}, domain.ErrUnauthorized
	}
	cl.InternalVisible = s.RequireProjectRole(ctx, cl.ProjectID, callerID, businessID, domain.FlowRoleMember) == nil
	if !cl.InternalVisible {
		cl.Internal = ""
	}
	return cl, nil
}

// SaveReleaseChangelog stores the edited internal and client changelogs of a
// release (T-382). Project members may save.
func (s *Service) SaveReleaseChangelog(ctx context.Context, callerID, businessID, releaseID int64, internal, client, language string) error {
	if !s.changelogOn(ctx, businessID, callerID) {
		return domain.ErrFeatureOff
	}
	if err := domain.ValidateChangelog(internal, client, language); err != nil {
		return err
	}
	projectID, err := s.requireReleaseMember(ctx, callerID, businessID, releaseID)
	if err != nil {
		return err
	}
	if err := s.repo.SaveReleaseChangelog(ctx, businessID, releaseID, internal, client, language); err != nil {
		return err
	}
	publishReleaseUpdated(releaseID, projectID, callerID)
	return nil
}

// SetReleaseTaskInternal marks a released task internal only, which leaves
// it out of the client changelog (T-382).
func (s *Service) SetReleaseTaskInternal(ctx context.Context, callerID, businessID, releaseID, taskID int64, internal bool) error {
	if !s.changelogOn(ctx, businessID, callerID) {
		return domain.ErrFeatureOff
	}
	projectID, err := s.requireReleaseMember(ctx, callerID, businessID, releaseID)
	if err != nil {
		return err
	}
	if err := s.repo.SetReleaseTaskInternal(ctx, businessID, releaseID, taskID, internal); err != nil {
		return err
	}
	publishReleaseUpdated(releaseID, projectID, callerID)
	return nil
}

// requireReleaseMember resolves the release's project within the business and
// checks the caller is a member of it. A release of another business is not
// found, not forbidden, so ids cannot be probed across businesses.
func (s *Service) requireReleaseMember(ctx context.Context, callerID, businessID, releaseID int64) (int64, error) {
	projectID, err := s.repo.ReleaseProjectID(ctx, businessID, releaseID)
	if err != nil {
		return 0, err
	}
	return projectID, s.RequireProjectRole(ctx, projectID, callerID, businessID, domain.FlowRoleMember)
}

// publishReleaseUpdated tells open Releases views of the project that a
// release's changelog changed.
func publishReleaseUpdated(releaseID, projectID, actorID int64) {
	wsbus.Publish(wsbus.Event{
		Topic:    fmt.Sprintf("project:%d", projectID),
		Type:     releaseUpdatedEvent,
		EntityID: releaseID,
		ActorID:  actorID,
	})
}
