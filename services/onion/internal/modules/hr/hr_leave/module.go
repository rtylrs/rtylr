package hr_leave

import (
	"context"
	"database/sql"
	"net/http"

	moduleinfra "github.com/voxire/onion/internal/modules/hr/hr_leave/internal/infrastructure"

	hrcore "github.com/voxire/onion/internal/modules/hr/hr_core"
	"github.com/voxire/onion/internal/modules/hr/hr_leave/internal/api"
	"github.com/voxire/onion/internal/modules/hr/hr_leave/internal/application"
	"github.com/voxire/onion/internal/modules/hr/hr_leave/internal/domain"
	internaljobs "github.com/voxire/onion/internal/modules/hr/hr_leave/internal/jobs"
	authPkg "github.com/voxire/onion/internal/platform/auth"
	platformjobs "github.com/voxire/onion/internal/platform/jobs"
	serverHttp "github.com/voxire/onion/internal/platform/server/http"
	"github.com/voxire/onion/internal/platform/tenant"
	hrleavev1 "github.com/voxire/voxie/gen/go/hr/leave/v1"
)

type hrCoreApprovalAdapter struct {
	core *hrcore.Module
}

func (a *hrCoreApprovalAdapter) GetApprovalChain(ctx context.Context, ownerID int64, requestType string) (*domain.ApprovalChainInfo, error) {
	chain, err := a.core.GetApprovalChain(ctx, ownerID, requestType)
	if err != nil {
		return nil, err
	}
	if chain == nil {
		return nil, nil
	}
	levels := make([]domain.ApprovalLevelInfo, 0, len(chain.Levels))
	for _, lv := range chain.Levels {
		levels = append(levels, domain.ApprovalLevelInfo{
			LevelOrder:         lv.LevelOrder,
			ApproverType:       lv.ApproverType,
			ApproverRoleID:     lv.ApproverRoleID,
			ApproverEmployeeID: lv.ApproverEmployeeID,
		})
	}
	return &domain.ApprovalChainInfo{
		TotalLevels: chain.TotalLevels,
		Levels:      levels,
	}, nil
}

func (a *hrCoreApprovalAdapter) GetEmployeeIDByUserID(ctx context.Context, ownerID, userID int64) (int64, error) {
	return a.core.GetEmployeeIDByUserID(ctx, ownerID, userID)
}

func (a *hrCoreApprovalAdapter) HasPermission(ctx context.Context, ownerID, employeeID int64, permissionKey string) (bool, error) {
	return a.core.HasPermission(ctx, ownerID, employeeID, permissionKey)
}

func (a *hrCoreApprovalAdapter) HasRole(ctx context.Context, ownerID, employeeID, roleID int64) (bool, error) {
	return a.core.HasRole(ctx, ownerID, employeeID, roleID)
}

func (a *hrCoreApprovalAdapter) ActiveEmployees(ctx context.Context, ownerID int64) ([]domain.EmployeeRef, error) {
	employees, err := a.core.ListActiveEmployees(ctx, ownerID)
	if err != nil {
		return nil, err
	}
	refs := make([]domain.EmployeeRef, 0, len(employees))
	for _, e := range employees {
		refs = append(refs, domain.EmployeeRef{ID: e.ID, UserID: e.UserID})
	}
	return refs, nil
}

func (a *hrCoreApprovalAdapter) EmployeeUserID(ctx context.Context, ownerID, employeeID int64) (int64, error) {
	return a.core.GetEmployeeUserID(ctx, ownerID, employeeID)
}

type Module struct {
	service *application.Service
}

func NewModule(ctx context.Context, db *sql.DB, hrCoreModule *hrcore.Module) *Module {
	adapter := &hrCoreApprovalAdapter{core: hrCoreModule}
	service := application.NewService(ctx, moduleinfra.NewRepository(db), adapter, adapter)
	service.SetEmployees(adapter)
	return &Module{service: service}
}

// LeaveNotice is one thing to tell people about a leave request.
type LeaveNotice = domain.LeaveNotice

// LeaveNotifier delivers leave notices; an adapter over notifications.
type LeaveNotifier = domain.LeaveNotifier

// Leave notification events.
const (
	LeaveRequested = domain.LeaveRequested
	LeaveApproved  = domain.LeaveApproved
	LeaveRejected  = domain.LeaveRejected
)

// SetNotifier lets requests reach their approvers and decisions reach the
// person who asked.
func (m *Module) SetNotifier(notifier LeaveNotifier) {
	m.service.SetNotifier(notifier)
}

// ApprovedLeaveEmployeeIDs returns the set of employee ids with an approved
// leave request covering the given date (YYYY-MM-DD) - used by Flow's
// business-wide "who's in today" presence view. Passing the same date as both
// bounds relies on ListLeaveCalendar's overlap query to mean "covers this one
// day." Authenticated callers are re-resolved to their verified business id;
// the ownerID argument remains for trusted internal callers without auth data.
func (m *Module) ApprovedLeaveEmployeeIDs(ctx context.Context, ownerID int64, date string) (map[int64]bool, error) {
	businessID := ownerID
	if authUser, ok := authPkg.GetAuthUser(ctx); ok && authUser != nil {
		resolved, err := tenant.ResolveBusinessID(ctx, authUser.BusinessID, authUser.UserID)
		if err != nil {
			return nil, err
		}
		businessID = resolved
	}
	if businessID <= 0 {
		return nil, domain.ErrLeaveAccessDenied
	}
	requests, err := m.service.GetLeaveCalendar(ctx, businessID, domain.LeaveCalendarParams{DateFrom: date, DateTo: date})
	if err != nil {
		return nil, err
	}
	onLeave := make(map[int64]bool, len(requests))
	for _, r := range requests {
		if r.Status == domain.LeaveStatusApproved {
			onLeave[r.EmployeeID] = true
		}
	}
	return onLeave, nil
}

// ApprovedLeaveRange is one approved leave request, dates as YYYY-MM-DD.
type ApprovedLeaveRange struct {
	EmployeeID int64
	StartDate  string
	EndDate    string
}

// ApprovedLeaveRanges returns the approved leave requests overlapping
// [from, to] (YYYY-MM-DD). Flow's cycle capacity reads it through a port to
// take leave days out of each person's available time. Business resolution
// follows ApprovedLeaveEmployeeIDs.
func (m *Module) ApprovedLeaveRanges(ctx context.Context, ownerID int64, from, to string) ([]ApprovedLeaveRange, error) {
	businessID := ownerID
	if authUser, ok := authPkg.GetAuthUser(ctx); ok && authUser != nil {
		resolved, err := tenant.ResolveBusinessID(ctx, authUser.BusinessID, authUser.UserID)
		if err != nil {
			return nil, err
		}
		businessID = resolved
	}
	if businessID <= 0 {
		return nil, domain.ErrLeaveAccessDenied
	}
	requests, err := m.service.GetLeaveCalendar(ctx, businessID, domain.LeaveCalendarParams{DateFrom: from, DateTo: to})
	if err != nil {
		return nil, err
	}
	ranges := make([]ApprovedLeaveRange, 0, len(requests))
	for _, r := range requests {
		if r.Status == domain.LeaveStatusApproved {
			ranges = append(ranges, ApprovedLeaveRange{EmployeeID: r.EmployeeID, StartDate: r.StartDate, EndDate: r.EndDate})
		}
	}
	return ranges, nil
}

func (m *Module) RegisterRoutes(ctx context.Context, router serverHttp.LegacyRouter, _ ...interface{}) {
	serverHttp.RegisterGET[api.GetLeaveCalendarRequest, api.GetLeaveCalendarResponse](
		ctx, router, api.GetLeaveCalendarRoutes(), &api.GetLeaveCalendarHandler{Service: m.service},
	)
}

func (m *Module) RegisterAPI(mux *http.ServeMux) {
	err := hrleavev1.RegisterLeaveServiceServer(
		api.NewLeaveService(m.service),
		hrleavev1.WithMux(mux),
	)
	if err != nil {
		panic(err)
	}
}

func (m *Module) GetAnonymousRoutes() []string {
	return []string{}
}

func (m *Module) RegisterJobs(ctx context.Context, registry *platformjobs.Registry) {
	internaljobs.Register(ctx, registry, m.service)
}

func (m *Module) RunMonthlyAccrual(ctx context.Context) error {
	return m.service.RunMonthlyAccrual(ctx)
}
