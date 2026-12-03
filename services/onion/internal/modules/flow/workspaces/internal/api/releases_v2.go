package api

import (
	"context"
	"errors"
	"net/http"

	"github.com/voxire/onion/internal/modules/flow/workspaces/internal/domain"
	"github.com/voxire/onion/internal/platform/onekiterrors"
	flowprojectv2 "github.com/voxire/voxie/gen/go/flow/project/v2"
)

func (a *ProjectAPIV2) ListProjectReleases(ctx context.Context, req *flowprojectv2.ListProjectReleasesRequest) (*flowprojectv2.ListProjectReleasesResponse, error) {
	if err := requireFlowPermission(ctx, "flow:projects:view"); err != nil {
		return nil, err
	}
	businessID, authUser, err := a.resolveBusinessID(ctx)
	if err != nil {
		return nil, err
	}
	page, limit, offset := resolvePagination(req.GetPage(), req.GetLimit())
	releases, total, err := a.Service.ListProjectReleases(ctx, authUser.UserID, businessID, req.GetId(), int64(limit), offset)
	if err != nil {
		return nil, releaseError(ctx, "ListProjectReleases failed", err)
	}
	out := make([]*flowprojectv2.ProjectRelease, 0, len(releases))
	for _, rel := range releases {
		out = append(out, toProjectReleaseV2(rel))
	}
	return &flowprojectv2.ListProjectReleasesResponse{
		Releases: out, Pagination: buildPagination(page, limit, total, len(out)),
	}, nil
}

func (a *ProjectAPIV2) CreateProjectRelease(ctx context.Context, req *flowprojectv2.CreateProjectReleaseRequest) (*flowprojectv2.CreateProjectReleaseResponse, error) {
	if err := requireFlowPermission(ctx, "flow:tasks:edit"); err != nil {
		return nil, err
	}
	businessID, authUser, err := a.resolveBusinessID(ctx)
	if err != nil {
		return nil, err
	}
	rel, err := a.Service.CreateRelease(ctx, authUser.UserID, businessID, req.GetProjectId(), req.GetVersion(), req.GetTaskIds())
	if err != nil {
		return nil, releaseError(ctx, "CreateProjectRelease failed", err)
	}
	return &flowprojectv2.CreateProjectReleaseResponse{Release: toProjectReleaseV2(rel)}, nil
}

func (a *ProjectAPIV2) DeleteProjectRelease(ctx context.Context, req *flowprojectv2.DeleteProjectReleaseRequest) (*flowprojectv2.DeleteProjectReleaseResponse, error) {
	if err := requireFlowPermission(ctx, "flow:tasks:edit"); err != nil {
		return nil, err
	}
	businessID, authUser, err := a.resolveBusinessID(ctx)
	if err != nil {
		return nil, err
	}
	if err := a.Service.DeleteRelease(ctx, authUser.UserID, businessID, req.GetId()); err != nil {
		return nil, releaseError(ctx, "DeleteProjectRelease failed", err)
	}
	return &flowprojectv2.DeleteProjectReleaseResponse{Message: "Release undone"}, nil
}

// releaseError maps release errors to responses. A switched-off feature and
// another business's release are both a plain 404.
func releaseError(ctx context.Context, msg string, err error) error {
	switch {
	case errors.Is(err, domain.ErrFeatureOff), errors.Is(err, domain.ErrReleaseNotFound):
		return onekiterrors.New(http.StatusNotFound, domain.ErrReleaseNotFound.Error())
	case errors.Is(err, domain.ErrInvalidReleaseVersion):
		return onekiterrors.New(http.StatusBadRequest, domain.ErrInvalidReleaseVersion.Error())
	case errors.Is(err, domain.ErrReleaseHasNoTasks):
		return onekiterrors.New(http.StatusBadRequest, domain.ErrReleaseHasNoTasks.Error())
	}
	if mapped := mapProjectV2Error(err); mapped != nil {
		return mapped
	}
	return workspaceInternalError(ctx, msg, err)
}

func toProjectReleaseV2(rel domain.Release) *flowprojectv2.ProjectRelease {
	tasks := make([]*flowprojectv2.ReleaseTask, 0, len(rel.Tasks))
	for _, t := range rel.Tasks {
		prs := make([]*flowprojectv2.ReleasePullRequest, 0, len(t.PullRequests))
		for _, pr := range t.PullRequests {
			prs = append(prs, &flowprojectv2.ReleasePullRequest{Ref: pr.Ref, Url: pr.URL})
		}
		tasks = append(tasks, &flowprojectv2.ReleaseTask{
			Id: t.ID, Identifier: t.Identifier, Title: t.Title, TaskType: t.TaskType, PullRequests: prs,
		})
	}
	return &flowprojectv2.ProjectRelease{
		Id: rel.ID, Version: rel.Version, Source: rel.Source, Environment: rel.Environment, Url: rel.URL,
		ReleasedAt:        rel.ReleasedAt.UTC().Format("2006-01-02T15:04:05Z"),
		NamedAfterVersion: domain.IsVersionName(rel.Version),
		Tasks:             tasks,
	}
}
