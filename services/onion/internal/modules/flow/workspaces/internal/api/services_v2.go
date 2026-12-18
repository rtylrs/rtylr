package api

import (
	"context"
	"encoding/json"
	"errors"
	"math"
	"net/http"
	"strconv"
	"time"

	"github.com/voxire/onion/internal/modules/flow/workspaces/internal/application"
	"github.com/voxire/onion/internal/modules/flow/workspaces/internal/domain"
	authPkg "github.com/voxire/onion/internal/platform/auth"
	"github.com/voxire/onion/internal/platform/onekiterrors"
	"github.com/voxire/onion/internal/platform/tenant"
	flowcyclev2 "github.com/voxire/voxie/gen/go/flow/cycle/v2"
	flowdashboardv2 "github.com/voxire/voxie/gen/go/flow/dashboard/v2"
	flowinsightsv2 "github.com/voxire/voxie/gen/go/flow/insights/v2"
	flowlabelv2 "github.com/voxire/voxie/gen/go/flow/label/v2"
	flowmilestonev2 "github.com/voxire/voxie/gen/go/flow/milestone/v2"
	flowviewv2 "github.com/voxire/voxie/gen/go/flow/view/v2"
)

// ─── shared auth helper for the simple v2 services ──────────────────────────

func resolveV2(ctx context.Context) (*authPkg.AuthUser, int64, error) {
	authUser, ok := authPkg.GetAuthUser(ctx)
	if !ok {
		return nil, 0, onekiterrors.PermissionDenied()
	}
	businessID, err := tenant.ResolveBusinessID(ctx, authUser.BusinessID, authUser.UserID)
	if err != nil {
		return nil, 0, onekiterrors.PermissionDenied()
	}
	return authUser, businessID, nil
}

// ─── dashboard/v2 ───────────────────────────────────────────────────────────

type DashboardAPIV2 struct{ Service *application.Service }

func NewDashboardAPIV2(s *application.Service) *DashboardAPIV2 { return &DashboardAPIV2{Service: s} }

func (a *DashboardAPIV2) GetFlowDashboard(ctx context.Context, _ *flowdashboardv2.GetFlowDashboardRequest) (*flowdashboardv2.GetFlowDashboardResponse, error) {
	caller, businessID, err := resolveV2(ctx)
	if err != nil {
		return nil, err
	}
	stats, err := a.Service.GetDashboardV2(ctx, businessID, caller.UserID)
	if err != nil {
		return nil, onekiterrors.New(http.StatusInternalServerError, "Failed to get dashboard")
	}
	myTasks := make([]*flowdashboardv2.DashboardTask, 0, len(stats.MyTasks))
	for _, t := range stats.MyTasks {
		dt := &flowdashboardv2.DashboardTask{
			Id: t.ID, Title: t.Title, Status: t.Status, Priority: t.Priority,
			ProjectName: t.ProjectName, ProjectColor: t.ProjectColor,
			AssigneeName: t.AssigneeName, AssigneeInitials: t.AssigneeInitials,
		}
		if t.DueDate != nil {
			dt.DueDate = &[]string{t.DueDate.Format("2006-01-02")}[0]
		}
		myTasks = append(myTasks, dt)
	}
	return &flowdashboardv2.GetFlowDashboardResponse{
		OpenTasks: stats.OpenTasks, InProgressTasks: stats.InProgressTasks,
		CompletedThisWeek: stats.CompletedThisWeek, OverdueTasks: stats.OverdueTasks,
		MyTasks: myTasks,
	}, nil
}

// ─── insights/v2 ────────────────────────────────────────────────────────────

type InsightsAPIV2 struct{ Service *application.Service }

func NewInsightsAPIV2(s *application.Service) *InsightsAPIV2 { return &InsightsAPIV2{Service: s} }

// GetInsights is the Flow overview over the projects the caller sees in their
// project list. Cycle time is in days.
func (a *InsightsAPIV2) GetInsights(ctx context.Context, _ *flowinsightsv2.GetInsightsRequest) (*flowinsightsv2.GetInsightsResponse, error) {
	caller, businessID, err := resolveV2(ctx)
	if err != nil {
		return nil, err
	}
	ins, err := a.Service.GetInsightsV2(ctx, caller.UserID, businessID, time.Now())
	if err != nil {
		return nil, workspaceInternalError(ctx, "GetInsightsV2 failed", err)
	}
	resp := &flowinsightsv2.GetInsightsResponse{
		CycleTime:    ins.CycleTime,
		TotalTasks:   clampInt32(int64(ins.TotalTasks)),
		DoneTasks:    clampInt32(int64(ins.DoneTasks)),
		Velocity:     make([]*flowinsightsv2.VelocityPoint, 0, len(ins.Velocity)),
		Burndown:     make([]*flowinsightsv2.BurndownPoint, 0, len(ins.Burndown)),
		TimeByMember: make([]*flowinsightsv2.MemberTime, 0, len(ins.TimeByMember)),
		Throughput:   make([]*flowinsightsv2.ThroughputPoint, 0, len(ins.Throughput)),
	}
	for _, v := range ins.Velocity {
		resp.Velocity = append(resp.Velocity, &flowinsightsv2.VelocityPoint{
			Cycle: v.Cycle, Completed: clampInt32(int64(v.Completed)), Total: clampInt32(int64(v.Total)),
			CompletionRate: v.CompletionRate,
		})
	}
	for _, b := range ins.Burndown {
		resp.Burndown = append(resp.Burndown, &flowinsightsv2.BurndownPoint{
			Day: clampInt32(int64(b.Day)), Ideal: b.Ideal, Actual: b.Actual,
		})
	}
	for _, m := range ins.TimeByMember {
		resp.TimeByMember = append(resp.TimeByMember, &flowinsightsv2.MemberTime{Id: m.ID, Name: m.Name, Hours: m.Hours})
	}
	for _, t := range ins.Throughput {
		resp.Throughput = append(resp.Throughput, &flowinsightsv2.ThroughputPoint{Week: t.Week, Completed: clampInt32(int64(t.Completed))})
	}
	return resp, nil
}

func (a *InsightsAPIV2) GetTeamWorkload(_ context.Context, req *flowinsightsv2.GetTeamWorkloadRequest) (*flowinsightsv2.GetTeamWorkloadResponse, error) {
	page, limit, _ := resolvePagination(req.GetPage(), req.GetLimit())
	return &flowinsightsv2.GetTeamWorkloadResponse{Pagination: buildPagination(page, limit, 0, 0)}, nil
}

// GetRoadmap is the caller's project list (same projects, order and progress)
// as timeline rows.
func (a *InsightsAPIV2) GetRoadmap(ctx context.Context, req *flowinsightsv2.GetRoadmapRequest) (*flowinsightsv2.GetRoadmapResponse, error) {
	caller, businessID, err := resolveV2(ctx)
	if err != nil {
		return nil, err
	}
	page, limit, offset := resolvePagination(req.GetPage(), req.GetLimit())
	projects, total, err := a.Service.ListProjectsV2(ctx, caller.UserID, businessID, "", "", "", int64(limit), offset)
	if err != nil {
		return nil, workspaceInternalError(ctx, "GetRoadmapV2 failed", err)
	}
	rows := make([]*flowinsightsv2.RoadmapProject, 0, len(projects))
	for _, p := range projects {
		row := &flowinsightsv2.RoadmapProject{
			Id: strconv.FormatInt(p.ID, 10), Name: p.Name, Color: p.Color, Description: p.Description,
			TaskCount: p.TaskCount, DoneCount: p.CompletedCount,
		}
		if p.TaskCount > 0 {
			row.Progress = p.CompletedCount * 100 / p.TaskCount
		}
		if p.StartDate != nil {
			row.StartDate = p.StartDate.Format("2006-01-02")
		}
		if p.DueDate != nil {
			row.TargetDate = p.DueDate.Format("2006-01-02")
		}
		rows = append(rows, row)
	}
	return &flowinsightsv2.GetRoadmapResponse{Projects: rows, Pagination: buildPagination(page, limit, total, len(rows))}, nil
}

// ─── label/v2 ───────────────────────────────────────────────────────────────

type LabelAPIV2 struct{ Service *application.Service }

func NewLabelAPIV2(s *application.Service) *LabelAPIV2 { return &LabelAPIV2{Service: s} }

func (a *LabelAPIV2) ListLabels(ctx context.Context, req *flowlabelv2.ListLabelsRequest) (*flowlabelv2.ListLabelsResponse, error) {
	_, businessID, err := resolveV2(ctx)
	if err != nil {
		return nil, err
	}
	page, limit, offset := resolvePagination(req.GetPage(), req.GetLimit())
	labels, total, err := a.Service.ListLabelsV2(ctx, businessID, int64(limit), offset)
	if err != nil {
		return nil, onekiterrors.New(http.StatusInternalServerError, "Failed to list labels")
	}
	out := make([]*flowlabelv2.Label, 0, len(labels))
	for _, l := range labels {
		out = append(out, &flowlabelv2.Label{
			Id: l.ID, Name: l.Name, Color: l.Color,
			CreatedAt: l.CreatedAt.Format("2006-01-02T15:04:05Z"),
		})
	}
	return &flowlabelv2.ListLabelsResponse{Labels: out, Pagination: buildPagination(page, limit, total, len(out))}, nil
}

func (a *LabelAPIV2) CreateLabel(ctx context.Context, req *flowlabelv2.CreateLabelRequest) (*flowlabelv2.CreateLabelResponse, error) {
	_, businessID, err := resolveV2(ctx)
	if err != nil {
		return nil, err
	}
	label, err := a.Service.CreateLabelV2(ctx, businessID, req.GetName(), req.GetColor())
	if err != nil {
		return nil, onekiterrors.New(http.StatusInternalServerError, "Failed to create label")
	}
	return &flowlabelv2.CreateLabelResponse{Label: &flowlabelv2.Label{
		Id: label.ID, Name: label.Name, Color: label.Color,
		CreatedAt: label.CreatedAt.Format("2006-01-02T15:04:05Z"),
	}}, nil
}

func (a *LabelAPIV2) UpdateLabel(ctx context.Context, req *flowlabelv2.UpdateLabelRequest) (*flowlabelv2.UpdateLabelResponse, error) {
	caller, businessID, err := resolveV2(ctx)
	if err != nil {
		return nil, err
	}
	if err := a.Service.UpdateLabel(ctx, req.GetId(), caller.UserID, businessID, domain.LabelInput{Name: req.GetName(), Color: req.GetColor()}); err != nil {
		return nil, onekiterrors.New(http.StatusInternalServerError, "Failed to update label")
	}
	return &flowlabelv2.UpdateLabelResponse{Message: "Label updated"}, nil
}

func (a *LabelAPIV2) DeleteLabel(ctx context.Context, req *flowlabelv2.DeleteLabelRequest) (*flowlabelv2.DeleteLabelResponse, error) {
	caller, businessID, err := resolveV2(ctx)
	if err != nil {
		return nil, err
	}
	if err := a.Service.DeleteLabel(ctx, req.GetId(), caller.UserID, businessID); err != nil {
		return nil, onekiterrors.New(http.StatusInternalServerError, "Failed to delete label")
	}
	return &flowlabelv2.DeleteLabelResponse{Message: "Label deleted"}, nil
}

func (a *LabelAPIV2) SetTaskLabels(ctx context.Context, req *flowlabelv2.SetTaskLabelsRequest) (*flowlabelv2.SetTaskLabelsResponse, error) {
	caller, businessID, err := resolveV2(ctx)
	if err != nil {
		return nil, err
	}

	// Setting a task's labels is a task mutation, so it takes the same tier as
	// the task handlers. The repository guard underneath only checks workspace
	// membership, which admits a viewer - so without this a viewer can relabel
	// any task they can see. The v1 handler had this check and carried the same
	// warning in a comment; v2 shipped without it.
	if roleErr := a.Service.RequireTaskRole(ctx, req.GetTaskId(), caller.UserID, businessID, domain.FlowRoleMember); roleErr != nil {
		return nil, onekiterrors.PermissionDenied()
	}

	if err := requireTaskLabels(ctx, a.Service, businessID, req.GetTaskId(), req.GetLabelIds()); err != nil {
		return nil, err
	}
	if err := a.Service.SetTaskLabels(ctx, req.GetTaskId(), caller.UserID, req.GetLabelIds()); err != nil {
		return nil, onekiterrors.New(http.StatusInternalServerError, "Failed to set task labels")
	}
	return &flowlabelv2.SetTaskLabelsResponse{Message: "Labels set"}, nil
}

// ─── cycle/v2 ───────────────────────────────────────────────────────────────

type CycleAPIV2 struct{ Service *application.Service }

func NewCycleAPIV2(s *application.Service) *CycleAPIV2 { return &CycleAPIV2{Service: s} }

func (a *CycleAPIV2) ListCycles(ctx context.Context, req *flowcyclev2.ListCyclesRequest) (*flowcyclev2.ListCyclesResponse, error) {
	caller, businessID, err := resolveV2(ctx)
	if err != nil {
		return nil, err
	}
	page, limit, offset := resolvePagination(req.GetPage(), req.GetLimit())
	cycles, total, err := a.Service.ListCyclesV2(ctx, req.GetProjectId(), businessID, caller.UserID, int64(limit), offset)
	if err != nil {
		return nil, onekiterrors.New(http.StatusInternalServerError, "Failed to list cycles")
	}
	out := make([]*flowcyclev2.Cycle, 0, len(cycles))
	for _, c := range cycles {
		out = append(out, toContractCycleV2(c))
	}
	return &flowcyclev2.ListCyclesResponse{Cycles: out, Pagination: buildPagination(page, limit, total, len(out))}, nil
}

func (a *CycleAPIV2) CreateCycle(ctx context.Context, req *flowcyclev2.CreateCycleRequest) (*flowcyclev2.CreateCycleResponse, error) {
	caller, businessID, err := resolveV2(ctx)
	if err != nil {
		return nil, err
	}
	// Creating a cycle writes to the project, so it takes the same member tier
	// as creating a task there. Without it anyone in the business could add
	// cycles to a project they cannot even open.
	if roleErr := a.Service.RequireProjectRole(ctx, req.GetProjectId(), caller.UserID, businessID, domain.FlowRoleMember); roleErr != nil {
		return nil, onekiterrors.PermissionDenied()
	}
	cycle, err := a.Service.CreateCycleV2(ctx, domain.CycleInput{
		BusinessID: businessID, ProjectID: req.ProjectId, Name: req.GetName(),
		Goal: req.GetGoal(), CreatedBy: caller.UserID,
	}, req.GetStartDate(), req.GetEndDate())
	if err != nil {
		// A bad date pair is the caller's mistake, not an outage. Reported as 500
		// it would look like a broken server and get retried forever.
		if errors.Is(err, application.ErrInvalidCycleDates) {
			return nil, onekiterrors.New(http.StatusBadRequest, "start_date and end_date are invalid")
		}
		if errors.Is(err, domain.ErrProjectInRecycleBin) {
			return nil, projectInRecycleBin()
		}
		return nil, onekiterrors.New(http.StatusInternalServerError, "Failed to create cycle")
	}
	publishCycleEvent("cycle.created", cycleCaller{UserID: caller.UserID, BusinessID: businessID, ProjectID: req.GetProjectId()}, cycle.ID)
	return &flowcyclev2.CreateCycleResponse{Cycle: toContractCycleV2(cycle)}, nil
}

// toContractCycleV2 is the single place a cycle becomes a contract cycle.
//
// The list and create mappers were written separately and each dropped a
// different subset of the fields the contract declares. The list sent only id,
// name, scope and completed, so every cycle serialised with project_id "0" and
// no dates or status, and the Cycles page could neither match a cycle to the
// selected project nor bucket it into Active, Upcoming or Completed. It
// rendered nothing at all, not even its empty state, for a project that did
// have a cycle.
//
// A zero date becomes an empty string rather than 0001-01-01, which is a date
// the client would have to special-case to recognise as absent.
func toContractCycleV2(c domain.Cycle) *flowcyclev2.Cycle {
	out := &flowcyclev2.Cycle{
		Id:        c.ID,
		Name:      c.Name,
		Status:    c.Status,
		StartDate: formatCycleDate(c.StartDate),
		EndDate:   formatCycleDate(c.EndDate),
		Scope:     int32(c.Scope),     // #nosec G115 -- Reviewed width conversion uses validated application limits and the established database or contract field width.
		Completed: int32(c.Completed), // #nosec G115 -- Reviewed width conversion uses validated application limits and the established database or contract field width.
	}
	// ProjectID is a pointer on the domain because workspace-era cycles had
	// none. The contract declares it non-optional, so an absent project stays
	// zero rather than dereferencing nil.
	if c.ProjectID != nil {
		out.ProjectId = *c.ProjectID
	}
	out.Goal = c.Goal
	if c.StartedAt != nil {
		out.StartedAt = c.StartedAt.UTC().Format(time.RFC3339)
	}
	if c.CompletedAt != nil {
		out.CompletedAt = c.CompletedAt.UTC().Format(time.RFC3339)
	}
	out.Totals = &flowcyclev2.CycleTotals{
		Backlog:   int32(c.Totals.Backlog),   // #nosec G115 -- task counts per cycle stay far below int32.
		Active:    int32(c.Totals.Active),    // #nosec G115 -- task counts per cycle stay far below int32.
		Done:      int32(c.Totals.Done),      // #nosec G115 -- task counts per cycle stay far below int32.
		Cancelled: int32(c.Totals.Cancelled), // #nosec G115 -- task counts per cycle stay far below int32.
	}
	out.EstimateMinutes = clampInt32(c.EstimateMinutes)
	out.CommittedPoints = clampInt32(int64(c.CommittedPoints))
	out.CompletedPoints = clampInt32(int64(c.CompletedPoints))
	out.ScopeAddedPoints = clampInt32(int64(c.ScopeAddedPoints))
	out.ScopeAddedCount = clampInt32(int64(c.ScopeAddedCount))
	for _, carry := range c.CarriedOver {
		out.CarriedOver = append(out.CarriedOver, &flowcyclev2.CycleCarryOver{
			FromCycleId: carry.FromCycleID, FromCycleName: carry.FromCycleName, TaskIds: carry.TaskIDs,
		})
	}
	return out
}

func clampInt32(v int64) int32 {
	switch {
	case v > math.MaxInt32:
		return math.MaxInt32
	case v < math.MinInt32:
		return math.MinInt32
	}
	return int32(v)
}

func formatCycleDate(t time.Time) string {
	if t.IsZero() {
		return ""
	}
	return t.Format("2006-01-02")
}

// ─── milestone/v2 ───────────────────────────────────────────────────────────

type MilestoneAPIV2 struct{ Service *application.Service }

func NewMilestoneAPIV2(s *application.Service) *MilestoneAPIV2 { return &MilestoneAPIV2{Service: s} }

func (a *MilestoneAPIV2) ListMilestones(ctx context.Context, req *flowmilestonev2.ListMilestonesRequest) (*flowmilestonev2.ListMilestonesResponse, error) {
	caller, businessID, err := resolveV2(ctx)
	if err != nil {
		return nil, err
	}
	page, limit, offset := resolvePagination(req.GetPage(), req.GetLimit())
	var projectID *int64
	if pid := req.GetProjectId(); pid != 0 {
		projectID = &pid
	}
	milestones, total, err := a.Service.ListMilestonesV2(ctx, businessID, projectID, caller.UserID, int64(limit), offset)
	if err != nil {
		return nil, onekiterrors.New(http.StatusInternalServerError, "Failed to list milestones")
	}
	out := make([]*flowmilestonev2.Milestone, 0, len(milestones))
	for _, m := range milestones {
		mp := &flowmilestonev2.MilestoneProject{}
		if m.Project != nil {
			mp.Name = m.Project.Name
			mp.Color = m.Project.Color
		}
		mv2 := &flowmilestonev2.Milestone{
			Id: m.ID, ProjectId: m.ProjectID, Name: m.Name,
			DoneCount: int32(m.DoneCount), TaskCount: int32(m.TaskCount), Status: m.Status, // #nosec G115 -- Reviewed width conversion uses validated application limits and the established database or contract field width.
			OverdueCount: int32(m.OverdueCount), // #nosec G115 -- Reviewed width conversion uses validated application limits and the established database or contract field width.
			Description:  m.Description,
			Project:      mp,
		}
		if !m.DueDate.IsZero() {
			mv2.TargetDate = m.DueDate.Format("2006-01-02")
		}
		out = append(out, mv2)
	}
	return &flowmilestonev2.ListMilestonesResponse{Milestones: out, Pagination: buildPagination(page, limit, total, len(out))}, nil
}

func (a *MilestoneAPIV2) CreateMilestone(ctx context.Context, req *flowmilestonev2.CreateMilestoneRequest) (*flowmilestonev2.CreateMilestoneResponse, error) {
	caller, businessID, err := resolveV2(ctx)
	if err != nil {
		return nil, err
	}
	if roleErr := a.Service.RequireProjectRole(ctx, req.GetProjectId(), caller.UserID, businessID, domain.FlowRoleMember); roleErr != nil {
		return nil, onekiterrors.PermissionDenied()
	}
	m, err := a.Service.CreateMilestoneV2(ctx, businessID, req.GetProjectId(), req.GetName(), req.GetDescription(), req.GetTargetDate())
	if err != nil {
		if errors.Is(err, application.ErrInvalidMilestoneDate) {
			return nil, onekiterrors.New(http.StatusBadRequest, "target_date is invalid")
		}
		return nil, onekiterrors.New(http.StatusInternalServerError, "Failed to create milestone")
	}
	resp := &flowmilestonev2.Milestone{
		Id: m.ID, ProjectId: m.ProjectID, Name: m.Name,
		Status: m.Status, Description: m.Description,
	}
	if !m.DueDate.IsZero() {
		resp.TargetDate = m.DueDate.Format("2006-01-02")
	}
	return &flowmilestonev2.CreateMilestoneResponse{Milestone: resp}, nil
}

func (a *MilestoneAPIV2) UpdateMilestone(ctx context.Context, req *flowmilestonev2.UpdateMilestoneRequest) (*flowmilestonev2.UpdateMilestoneResponse, error) {
	caller, businessID, err := resolveV2(ctx)
	if err != nil {
		return nil, err
	}

	var dueDate time.Time
	if req.GetTargetDate() != "" {
		parsed, parseErr := time.Parse("2006-01-02", req.GetTargetDate())
		if parseErr != nil {
			return nil, onekiterrors.New(http.StatusBadRequest, "Invalid target_date")
		}
		dueDate = parsed
	}

	if err := a.Service.UpdateMilestoneV2(ctx, domain.UpdateMilestoneInput{
		ID:          req.GetId(),
		ActorID:     caller.UserID,
		BusinessID:  businessID,
		Name:        req.GetName(),
		Description: req.GetDescription(),
		Status:      req.GetStatus(),
		DueDate:     dueDate,
	}); err != nil {
		if errors.Is(err, domain.ErrUnauthorized) {
			return nil, onekiterrors.PermissionDenied()
		}
		return nil, onekiterrors.New(http.StatusInternalServerError, "Failed to update milestone")
	}
	return &flowmilestonev2.UpdateMilestoneResponse{}, nil
}

func (a *MilestoneAPIV2) DeleteMilestone(ctx context.Context, req *flowmilestonev2.DeleteMilestoneRequest) (*flowmilestonev2.DeleteMilestoneResponse, error) {
	caller, businessID, err := resolveV2(ctx)
	if err != nil {
		return nil, err
	}
	projectID, err := a.Service.MilestoneProjectID(ctx, req.GetId(), businessID)
	if err != nil {
		return nil, onekiterrors.New(http.StatusInternalServerError, "Failed to delete milestone")
	}
	if projectID == 0 {
		return nil, onekiterrors.New(http.StatusNotFound, "Milestone not found")
	}
	if roleErr := a.Service.RequireProjectRole(ctx, projectID, caller.UserID, businessID, domain.FlowRoleAdmin); roleErr != nil {
		return nil, onekiterrors.PermissionDenied()
	}
	if err := a.Service.DeleteMilestoneV2(ctx, req.GetId(), projectID); err != nil {
		if errors.Is(err, domain.ErrUnauthorized) {
			return nil, onekiterrors.PermissionDenied()
		}
		return nil, onekiterrors.New(http.StatusInternalServerError, "Failed to delete milestone")
	}
	return &flowmilestonev2.DeleteMilestoneResponse{}, nil
}

// ─── view/v2 ────────────────────────────────────────────────────────────────

type ViewAPIV2 struct{ Service *application.Service }

func NewViewAPIV2(s *application.Service) *ViewAPIV2 { return &ViewAPIV2{Service: s} }

func (a *ViewAPIV2) ListViews(ctx context.Context, req *flowviewv2.ListViewsRequest) (*flowviewv2.ListViewsResponse, error) {
	caller, businessID, err := resolveV2(ctx)
	if err != nil {
		return nil, err
	}
	page, limit, offset := resolvePagination(req.GetPage(), req.GetLimit())
	views, total, err := a.Service.ListViewsV2(ctx, businessID, caller.UserID, int64(limit), offset)
	if err != nil {
		return nil, onekiterrors.New(http.StatusInternalServerError, "Failed to list views")
	}
	out := make([]*flowviewv2.View, 0, len(views))
	for _, v := range views {
		filtersJSON, err := json.Marshal(v.Filters)
		if err != nil {
			return nil, onekiterrors.New(http.StatusInternalServerError, "Failed to encode view filters")
		}
		out = append(out, &flowviewv2.View{
			Id: v.ID, Name: v.Name, Icon: v.Icon, Filters: string(filtersJSON),
			GroupBy: v.GroupBy, SortBy: v.SortBy, SortDir: v.SortDir,
			Visibility: v.Visibility,
		})
	}
	return &flowviewv2.ListViewsResponse{Views: out, Pagination: buildPagination(page, limit, total, len(out))}, nil
}

func (a *ViewAPIV2) CreateView(ctx context.Context, req *flowviewv2.CreateViewRequest) (*flowviewv2.CreateViewResponse, error) {
	caller, businessID, err := resolveV2(ctx)
	if err != nil {
		return nil, err
	}
	v, err := a.Service.CreateViewV2(ctx, businessID, caller.UserID, req.GetName(), req.GetIcon(), req.GetFilters(), req.GetGroupBy(), req.GetSortBy(), req.GetSortDir(), req.GetVisibility())
	if err != nil {
		return nil, onekiterrors.New(http.StatusInternalServerError, "Failed to create view")
	}
	filtersOut, err := json.Marshal(v.Filters)
	if err != nil {
		return nil, onekiterrors.New(http.StatusInternalServerError, "Failed to encode view filters")
	}
	return &flowviewv2.CreateViewResponse{View: &flowviewv2.View{
		Id: v.ID, Name: v.Name, Icon: v.Icon, Filters: string(filtersOut),
		GroupBy: v.GroupBy, SortBy: v.SortBy, SortDir: v.SortDir,
		Visibility: v.Visibility,
	}}, nil
}

func (a *ViewAPIV2) UpdateView(ctx context.Context, req *flowviewv2.UpdateViewRequest) (*flowviewv2.UpdateViewResponse, error) {
	caller, businessID, err := resolveV2(ctx)
	if err != nil {
		return nil, err
	}
	if err := a.Service.UpdateViewV2(
		ctx, caller.UserID, businessID, req.GetId(),
		req.GetName(), req.GetIcon(), req.GetFilters(),
		req.GetGroupBy(), req.GetSortBy(), req.GetSortDir(), req.GetVisibility(),
	); err != nil {
		return nil, onekiterrors.New(http.StatusInternalServerError, "Failed to update view")
	}
	return &flowviewv2.UpdateViewResponse{}, nil
}

func (a *ViewAPIV2) DeleteView(ctx context.Context, req *flowviewv2.DeleteViewRequest) (*flowviewv2.DeleteViewResponse, error) {
	caller, _, err := resolveV2(ctx)
	if err != nil {
		return nil, err
	}
	_, businessID, bizErr := resolveV2(ctx)
	if bizErr != nil {
		return nil, bizErr
	}
	if err := a.Service.DeleteView(ctx, req.GetId(), caller.UserID, businessID); err != nil {
		return nil, onekiterrors.New(http.StatusInternalServerError, "Failed to delete view")
	}
	return &flowviewv2.DeleteViewResponse{}, nil
}
