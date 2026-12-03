package application

import (
	"context"

	"github.com/voxire/onion/internal/modules/flow/workspaces/internal/domain"
)

// ListProjectReleases returns a project's releases with their tasks (T-378),
// for anyone who may open the project.
func (s *Service) ListProjectReleases(ctx context.Context, callerID, businessID, projectID int64) ([]domain.Release, error) {
	if !s.opensProject(ctx, projectID, callerID, businessID) {
		return nil, domain.ErrUnauthorized
	}
	return s.repo.ListProjectReleases(ctx, businessID, projectID)
}

// CreateRelease is "Mark released": project members record that the given
// tasks shipped in a version they name.
func (s *Service) CreateRelease(ctx context.Context, callerID, businessID, projectID int64, version string, taskIDs []int64) (domain.Release, error) {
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
	return rel, nil
}

// attachTaskReleases fills ReleasedVersion and ReleasedAt on a page of tasks
// of one business.
func (s *Service) attachTaskReleases(ctx context.Context, tasks []domain.Task) error {
	if len(tasks) == 0 {
		return nil
	}
	return s.repo.AttachTaskReleases(ctx, tasks[0].BusinessID, tasks)
}
