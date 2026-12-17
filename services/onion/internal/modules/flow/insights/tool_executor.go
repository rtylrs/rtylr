package flow_insights

import (
	"context"
	"errors"

	authPkg "github.com/voxire/onion/internal/platform/auth"
	"github.com/voxire/onion/internal/platform/authorization"
	"github.com/voxire/onion/internal/platform/onekiterrors"
	"github.com/voxire/onion/internal/platform/tenant"
)

const (
	getFlowInsightsToolName     = "flow.get_insights"
	getFlowTeamWorkloadToolName = "flow.get_team_workload"
	getFlowRoadmapToolName      = "flow.get_roadmap"
)

// insightToolPermissions is the permission each tool takes: the one Flow asks
// for on the page that shows the same figures. A tool absent from it never
// runs.
var insightToolPermissions = map[string]string{
	getFlowInsightsToolName:     "flow:tasks:view",
	getFlowTeamWorkloadToolName: "flow:team:manage",
	getFlowRoadmapToolName:      "flow:projects:view",
}

func (m *Module) ExecuteCaretTool(ctx context.Context, name string, _ map[string]any) (map[string]any, bool, error) {
	permission, known := insightToolPermissions[name]
	if !known {
		return nil, false, nil
	}
	userID, businessID, err := flowInsightsToolIdentity(ctx, permission)
	if err != nil {
		return nil, true, err
	}

	switch name {
	case getFlowInsightsToolName:
		stats, err := m.service.GetInsights(ctx, businessID)
		if err != nil {
			return nil, true, err
		}
		return map[string]any{"insights": stats}, true, nil
	case getFlowTeamWorkloadToolName:
		workload, err := m.service.GetTeamWorkload(ctx, businessID)
		if err != nil {
			return nil, true, err
		}
		return map[string]any{
			"members":  workload.Members,
			"returned": len(workload.Members),
		}, true, nil
	case getFlowRoadmapToolName:
		roadmap, err := m.service.GetRoadmapForUser(ctx, businessID, userID)
		if err != nil {
			return nil, true, err
		}
		return map[string]any{
			"projects": roadmap.Projects,
			"returned": len(roadmap.Projects),
		}, true, nil
	default:
		return nil, false, nil
	}
}

// flowInsightsToolIdentity returns the caller and their active business once
// they hold permission with a Flow assignment scope, as Flow's own tools ask.
func flowInsightsToolIdentity(ctx context.Context, permission string) (userID, businessID int64, err error) {
	authUser, ok := authPkg.GetAuthUser(ctx)
	if !ok || authUser == nil || authUser.UserID <= 0 {
		return 0, 0, errors.New("authentication is required")
	}
	if !authPkg.HasAppPermission(authUser, authorization.AppFlow, permission) ||
		!authPkg.HasAnyAppScope(authUser, authorization.AppFlow) {
		return 0, 0, onekiterrors.PermissionDenied()
	}
	businessID, err = tenant.ResolveBusinessID(ctx, authUser.BusinessID, authUser.UserID)
	if err != nil {
		return 0, 0, errors.New("business context is required")
	}
	return authUser.UserID, businessID, nil
}
