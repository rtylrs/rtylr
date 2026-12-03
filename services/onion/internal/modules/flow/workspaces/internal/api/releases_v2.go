package api

import (
	"context"
	"errors"
	"net/http"

	"github.com/voxire/onion/internal/modules/flow/workspaces/internal/domain"
	"github.com/voxire/onion/internal/platform/onekiterrors"
	flowprojectv2 "github.com/voxire/voxie/gen/go/flow/project/v2"
)

// maxReleaseTasks bounds one "Mark released" request.
const maxReleaseTasks = 500

func (a *ProjectAPIV2) ListProjectReleases(ctx context.Context, req *flowprojectv2.ListProjectReleasesRequest) (*flowprojectv2.ListProjectReleasesResponse, error) {
	if err := requireFlowPermission(ctx, "flow:projects:view"); err != nil {
		return nil, err
	}
	businessID, authUser, err := a.resolveBusinessID(ctx)
	if err != nil {
		return nil, err
	}
	releases, err := a.Service.ListProjectReleases(ctx, authUser.UserID, businessID, req.GetId())
	if err != nil {
		if mapped := mapProjectV2Error(err); mapped != nil {
			return nil, mapped
		}
		return nil, workspaceInternalError(ctx, "ListProjectReleases failed", err)
	}
	out := make([]*flowprojectv2.ProjectRelease, 0, len(releases))
	for _, rel := range releases {
		out = append(out, toProjectReleaseV2(rel))
	}
	return &flowprojectv2.ListProjectReleasesResponse{Releases: out}, nil
}

func (a *ProjectAPIV2) CreateProjectRelease(ctx context.Context, req *flowprojectv2.CreateProjectReleaseRequest) (*flowprojectv2.CreateProjectReleaseResponse, error) {
	if err := requireFlowPermission(ctx, "flow:tasks:edit"); err != nil {
		return nil, err
	}
	if len(req.GetTaskIds()) > maxReleaseTasks {
		return nil, onekiterrors.New(http.StatusBadRequest, "A release can list at most 500 tasks")
	}
	businessID, authUser, err := a.resolveBusinessID(ctx)
	if err != nil {
		return nil, err
	}
	rel, err := a.Service.CreateRelease(ctx, authUser.UserID, businessID, req.GetProjectId(), req.GetVersion(), req.GetTaskIds())
	if err != nil {
		switch {
		case errors.Is(err, domain.ErrInvalidReleaseVersion):
			return nil, onekiterrors.New(http.StatusBadRequest, domain.ErrInvalidReleaseVersion.Error())
		case errors.Is(err, domain.ErrReleaseHasNoTasks):
			return nil, onekiterrors.New(http.StatusBadRequest, domain.ErrReleaseHasNoTasks.Error())
		}
		if mapped := mapProjectV2Error(err); mapped != nil {
			return nil, mapped
		}
		return nil, workspaceInternalError(ctx, "CreateProjectRelease failed", err)
	}
	publishBusinessEvent("project.updated", businessID, req.GetProjectId(), authUser.UserID)
	return &flowprojectv2.CreateProjectReleaseResponse{Release: toProjectReleaseV2(rel)}, nil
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
		ReleasedAt: rel.ReleasedAt.UTC().Format("2006-01-02T15:04:05Z"), Tasks: tasks,
	}
}
