package api

import (
	"context"
	"database/sql"
	"errors"
	"net/http"

	"github.com/voxire/onion/internal/modules/flow/workspaces/internal/application"
	"github.com/voxire/onion/internal/modules/flow/workspaces/internal/domain"
	"github.com/voxire/onion/internal/platform/logger"
	"github.com/voxire/onion/internal/platform/onekiterrors"
	flowtaskv2 "github.com/voxire/voxie/gen/go/flow/task/v2"
)

func followResponse(state application.FollowState) *flowtaskv2.TaskFollowResponse {
	return &flowtaskv2.TaskFollowResponse{Following: state.Following, Followers: int32(min(state.Followers, 1<<30))} // #nosec G115 -- capped above.
}

func followError(ctx context.Context, err error) error {
	if errors.Is(err, domain.ErrUnauthorized) || errors.Is(err, sql.ErrNoRows) {
		return onekiterrors.PermissionDenied()
	}
	logger.Ctx(ctx).Error("task follow failed", logger.Error(err))
	return onekiterrors.New(http.StatusInternalServerError, "Failed to update following")
}

func (a *TaskAPIV2) GetTaskFollow(ctx context.Context, req *flowtaskv2.GetTaskFollowRequest) (*flowtaskv2.TaskFollowResponse, error) {
	if err := requireFlowPermission(ctx, "flow:tasks:view"); err != nil {
		return nil, err
	}
	caller, businessID, err := a.resolveAuth(ctx)
	if err != nil {
		return nil, err
	}
	state, err := a.Service.TaskFollowState(ctx, businessID, caller.UserID, req.GetTaskId())
	if err != nil {
		return nil, followError(ctx, err)
	}
	return followResponse(state), nil
}

func (a *TaskAPIV2) SetTaskFollow(ctx context.Context, req *flowtaskv2.SetTaskFollowRequest) (*flowtaskv2.TaskFollowResponse, error) {
	if err := requireFlowPermission(ctx, "flow:tasks:view"); err != nil {
		return nil, err
	}
	caller, businessID, err := a.resolveAuth(ctx)
	if err != nil {
		return nil, err
	}
	state, err := a.Service.SetTaskFollowing(ctx, businessID, caller.UserID, req.GetTaskId(), req.GetFollowing())
	if err != nil {
		return nil, followError(ctx, err)
	}
	return followResponse(state), nil
}

func (a *TaskAPIV2) ListMentionGroups(ctx context.Context, req *flowtaskv2.ListMentionGroupsRequest) (*flowtaskv2.ListMentionGroupsResponse, error) {
	if err := requireFlowPermission(ctx, "flow:tasks:view"); err != nil {
		return nil, err
	}
	caller, businessID, err := a.resolveAuth(ctx)
	if err != nil {
		return nil, err
	}
	groups, err := a.Service.MentionGroups(ctx, businessID, caller.UserID, req.GetTaskId())
	if err != nil {
		return nil, followError(ctx, err)
	}
	out := make([]*flowtaskv2.MentionGroup, 0, len(groups))
	for _, g := range groups {
		out = append(out, &flowtaskv2.MentionGroup{Name: g.Name, People: int32(min(g.People, 1<<30))}) // #nosec G115 -- capped above.
	}
	return &flowtaskv2.ListMentionGroupsResponse{Groups: out}, nil
}
