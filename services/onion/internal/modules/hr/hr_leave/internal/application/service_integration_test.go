package application

import (
	"context"
	"errors"
	"fmt"
	"testing"
	"time"

	"github.com/voxire/onion/internal/modules/hr/hr_leave/internal/domain"
	"github.com/voxire/onion/internal/modules/hr/hr_leave/internal/infrastructure"
	authPkg "github.com/voxire/onion/internal/platform/auth"
	"github.com/voxire/onion/internal/platform/authorization"
	"github.com/voxire/onion/internal/testutil"
)

// TestGetLeaveBalances_ScopesToCallerAgainstARealRepository exercises the new
// authorization check through a real database rather than a fake, since
// scopeLeaveRequests being correct in isolation (authorization_test.go)
// doesn't prove the resolved employee id actually reaches the repository call.
func TestGetLeaveBalances_ScopesToCallerAgainstARealRepository(t *testing.T) {
	db := testutil.OpenDB(t)
	repo := infrastructure.NewRepository(db)
	ctx := context.Background()
	ownerID := testutil.OwnerID
	year := int32(2031)
	name := fmt.Sprintf("Balance scoping test %d", time.Now().UnixNano())

	lt, err := repo.CreateLeaveType(ctx, ownerID, domain.LeaveTypeRecord{
		Name: name, RequiresApproval: false, IsActive: true,
	})
	if err != nil {
		t.Fatalf("CreateLeaveType: %v", err)
	}
	t.Cleanup(func() { _, _ = db.ExecContext(ctx, "DELETE FROM hr_leave_types WHERE id = ?", lt.ID) })

	const callerEmployeeID = 4201
	const otherEmployeeID = 4202

	for _, employeeID := range []int64{callerEmployeeID, otherEmployeeID} {
		if err := repo.UpsertLeaveBalance(ctx, ownerID, domain.LeaveBalanceRecord{
			EmployeeID: employeeID, LeaveTypeID: lt.ID, Year: year, EntitledDays: 20,
		}); err != nil {
			t.Fatalf("UpsertLeaveBalance(%d): %v", employeeID, err)
		}
		t.Cleanup(func() {
			_, _ = db.ExecContext(ctx, "DELETE FROM hr_leave_balances WHERE employee_id = ? AND year = ?", employeeID, year)
		})
	}

	t.Run("an ordinary caller is narrowed to their own balances regardless of what they asked for", func(t *testing.T) {
		svc := &Service{repo: repo, permissions: fakeLeavePermissionProvider{employeeID: callerEmployeeID}}

		balances, err := svc.GetLeaveBalances(ctx, ownerID, 9001, otherEmployeeID, year)
		if err != nil {
			t.Fatalf("GetLeaveBalances: %v", err)
		}
		for _, b := range balances {
			if b.EmployeeID != callerEmployeeID {
				t.Fatalf("balance for employee %d leaked to a caller scoped to %d", b.EmployeeID, callerEmployeeID)
			}
		}
	})

	t.Run("an approver sees the requested employee's balances", func(t *testing.T) {
		svc := &Service{
			repo:        repo,
			permissions: fakeLeavePermissionProvider{employeeID: callerEmployeeID, canApprove: true},
		}

		balances, err := svc.GetLeaveBalances(ctx, ownerID, 9001, otherEmployeeID, year)
		if err != nil {
			t.Fatalf("GetLeaveBalances: %v", err)
		}
		found := false
		for _, b := range balances {
			if b.EmployeeID == otherEmployeeID {
				found = true
			}
		}
		if !found {
			t.Fatal("approver did not receive the requested employee's balance")
		}
	})
}

func TestGetLeaveBalances_DeniesUnresolvableCallerAgainstARealRepository(t *testing.T) {
	db := testutil.OpenDB(t)
	repo := infrastructure.NewRepository(db)

	svc := &Service{
		repo:        repo,
		permissions: fakeLeavePermissionProvider{employeeErr: errors.New("employee lookup failed")},
	}

	_, err := svc.GetLeaveBalances(context.Background(), testutil.OwnerID, 9001, 4202, 2031)
	if !errors.Is(err, domain.ErrLeaveAccessDenied) {
		t.Fatalf("error = %v, want ErrLeaveAccessDenied", err)
	}
}

type mappedLeavePermissions struct {
	employees map[int64]int64
}

func (m mappedLeavePermissions) GetEmployeeIDByUserID(_ context.Context, _, userID int64) (int64, error) {
	if id, ok := m.employees[userID]; ok {
		return id, nil
	}
	return 0, errors.New("not found")
}

func (mappedLeavePermissions) HasPermission(context.Context, int64, int64, string) (bool, error) {
	return false, nil
}

func (mappedLeavePermissions) HasRole(context.Context, int64, int64, int64) (bool, error) {
	return false, nil
}

func dashHRContext(userID int64, isOwner bool, permissions ...string) context.Context {
	return authPkg.WithAuthUser(context.Background(), &authPkg.AuthUser{
		UserID:     userID,
		BusinessID: testutil.OwnerID,
		EffectiveAccess: &authorization.EffectiveAccess{
			BusinessID: testutil.OwnerID,
			IsOwner:    isOwner,
			Apps: []authorization.EffectiveAppAccess{
				{
					AppID:       authorization.AppHR,
					Licensed:    true,
					HasAccess:   true,
					Permissions: permissions,
				},
			},
		},
	})
}

func TestLeaveRequestLifecycle_CreateListApproveUpdatesBalance(t *testing.T) {
	db := testutil.OpenDB(t)
	repo := infrastructure.NewRepository(db)
	ctx := context.Background()
	ownerID := testutil.OwnerID

	const (
		employeeUserID   = int64(9101)
		employeeID       = int64(4301)
		colleagueUserID  = int64(9102)
		colleagueEmpID   = int64(4302)
		hrAdminUserID    = int64(9103)
		hrAdminEmpID     = int64(4303)
		leaveYear        = int32(2036)
		leaveDate        = "2036-06-15"
	)

	lt, err := repo.CreateLeaveType(ctx, ownerID, domain.LeaveTypeRecord{
		Name:             fmt.Sprintf("Lifecycle Annual %d", time.Now().UnixNano()),
		IsPaid:           true,
		RequiresApproval: true,
		IsActive:         true,
	})
	if err != nil {
		t.Fatalf("CreateLeaveType: %v", err)
	}
	t.Cleanup(func() {
		_, _ = db.ExecContext(ctx, "DELETE FROM hr_leave_requests WHERE leave_type_id = ?", lt.ID)
		_, _ = db.ExecContext(ctx, "DELETE FROM hr_leave_balances WHERE leave_type_id = ?", lt.ID)
		_, _ = db.ExecContext(ctx, "DELETE FROM hr_leave_types WHERE id = ?", lt.ID)
	})

	for _, empID := range []int64{employeeID, hrAdminEmpID} {
		if err := repo.UpsertLeaveBalance(ctx, ownerID, domain.LeaveBalanceRecord{
			EmployeeID: empID, LeaveTypeID: lt.ID, Year: leaveYear, EntitledDays: 15,
		}); err != nil {
			t.Fatalf("UpsertLeaveBalance(%d): %v", empID, err)
		}
	}

	svc := &Service{
		repo: repo,
		permissions: mappedLeavePermissions{
			employees: map[int64]int64{
				employeeUserID:  employeeID,
				colleagueUserID: colleagueEmpID,
				hrAdminUserID:   hrAdminEmpID,
			},
		},
	}

	empCtx := dashHRContext(employeeUserID, false, "hr:time_off:request")
	colleagueCtx := dashHRContext(colleagueUserID, false, "hr:time_off:request")
	hrAdminCtx := dashHRContext(hrAdminUserID, false, "hr:time_off:request", "hr:time_off:approve")

	created, err := svc.CreateLeaveRequest(empCtx, ownerID, employeeUserID, domain.LeaveRequestRecord{
		EmployeeID:  employeeID,
		LeaveTypeID: lt.ID,
		StartDate:   leaveDate,
		EndDate:     leaveDate,
		Notes:       "Family event",
	})
	if err != nil {
		t.Fatalf("CreateLeaveRequest: %v", err)
	}

	// Employee sees their own pending request in the unfiltered list.
	empReqs, empTotal, err := svc.ListLeaveRequests(empCtx, ownerID, employeeUserID, domain.ListLeaveRequestsParams{Limit: 50})
	if err != nil {
		t.Fatalf("employee ListLeaveRequests: %v", err)
	}
	if empTotal < 1 || !hasRequestWithStatus(empReqs, created.ID, domain.LeaveStatusPending) {
		t.Fatalf("employee list missing pending request %d: total=%d reqs=%+v", created.ID, empTotal, empReqs)
	}

	// Colleague without approve permission cannot see employee's request even if requesting employeeID.
	colReqs, _, err := svc.ListLeaveRequests(colleagueCtx, ownerID, colleagueUserID, domain.ListLeaveRequestsParams{
		EmployeeID: employeeID,
		Limit:      50,
	})
	if err != nil {
		t.Fatalf("colleague ListLeaveRequests: %v", err)
	}
	if hasRequestWithStatus(colReqs, created.ID, domain.LeaveStatusPending) {
		t.Fatalf("colleague should not see employee %d request %d", employeeID, created.ID)
	}

	// Dash HR Admin (holding hr:time_off:approve, no HR-internal role) sees the request in the team list.
	adminReqs, _, err := svc.ListLeaveRequests(hrAdminCtx, ownerID, hrAdminUserID, domain.ListLeaveRequestsParams{Limit: 50})
	if err != nil {
		t.Fatalf("hr admin ListLeaveRequests: %v", err)
	}
	if !hasRequestWithStatus(adminReqs, created.ID, domain.LeaveStatusPending) {
		t.Fatalf("hr admin list missing pending request %d: reqs=%+v", created.ID, adminReqs)
	}

	// Ordinary employee cannot approve.
	if err := svc.ApproveLeave(colleagueCtx, ownerID, created.ID, colleagueUserID); !errors.Is(err, domain.ErrLeaveApproverNotAllowed) {
		t.Fatalf("colleague ApproveLeave error = %v, want ErrLeaveApproverNotAllowed", err)
	}

	// Self-approval stays forbidden even for an approver.
	ownReq, err := svc.CreateLeaveRequest(hrAdminCtx, ownerID, hrAdminUserID, domain.LeaveRequestRecord{
		EmployeeID:  hrAdminEmpID,
		LeaveTypeID: lt.ID,
		StartDate:   "2036-06-20",
		EndDate:     "2036-06-20",
	})
	if err != nil {
		t.Fatalf("hr admin CreateLeaveRequest: %v", err)
	}
	if err := svc.ApproveLeave(hrAdminCtx, ownerID, ownReq.ID, hrAdminUserID); !errors.Is(err, domain.ErrLeaveSelfApproval) {
		t.Fatalf("self ApproveLeave error = %v, want ErrLeaveSelfApproval", err)
	}

	// Dash HR Admin approves the employee's request; balance moves from pending to used.
	if err := svc.ApproveLeave(hrAdminCtx, ownerID, created.ID, hrAdminUserID); err != nil {
		t.Fatalf("hr admin ApproveLeave: %v", err)
	}

	balances, err := svc.GetLeaveBalances(empCtx, ownerID, employeeUserID, employeeID, leaveYear)
	if err != nil {
		t.Fatalf("GetLeaveBalances after approval: %v", err)
	}
	var found *domain.LeaveBalanceRecord
	for i := range balances {
		if balances[i].LeaveTypeID == lt.ID {
			found = &balances[i]
			break
		}
	}
	if found == nil {
		t.Fatalf("leave balance for type %d not found", lt.ID)
	}
	if found.PendingDays != 0 || found.UsedDays != 1 {
		t.Fatalf("balance after approval = pending %.2f used %.2f, want pending 0 used 1", found.PendingDays, found.UsedDays)
	}
}

func hasRequestWithStatus(reqs []domain.LeaveRequestRecord, id int64, status string) bool {
	for _, r := range reqs {
		if r.ID == id && r.Status == status {
			return true
		}
	}
	return false
}

func TestCreateLeaveRequest_FutureYearAutoCreatesBalanceFromYearlyAllowance(t *testing.T) {
	db := testutil.OpenDB(t)
	repo := infrastructure.NewRepository(db)
	ctx := context.Background()
	ownerID := testutil.OwnerID
	nextYear := int32(time.Now().UTC().Year()) + 1
	suffix := time.Now().UnixNano()

	empRes, err := db.ExecContext(ctx,
		`INSERT INTO hr_employees (owner_id, business_id, first_name, last_name, email, status) VALUES (?, ?, 'Future', 'Tester', ?, 'active')`,
		ownerID, ownerID, fmt.Sprintf("future-leave-%d@example.test", suffix),
	)
	if err != nil {
		t.Fatalf("insert hr_employees: %v", err)
	}
	employeeID, err := empRes.LastInsertId()
	if err != nil {
		t.Fatalf("employee last insert id: %v", err)
	}

	lt, err := repo.CreateLeaveType(ctx, ownerID, domain.LeaveTypeRecord{
		Name:             fmt.Sprintf("Next Year Annual %d", suffix),
		IsPaid:           true,
		RequiresApproval: true,
		AccrualRule:      domain.AccrualRuleAnnual,
		AccrualAmount:    15,
		IsActive:         true,
	})
	if err != nil {
		t.Fatalf("CreateLeaveType: %v", err)
	}
	unpaidNoAllowance, err := repo.CreateLeaveType(ctx, ownerID, domain.LeaveTypeRecord{
		Name:             fmt.Sprintf("Zero Allowance %d", suffix),
		IsPaid:           false,
		RequiresApproval: true,
		AccrualRule:      domain.AccrualRuleNone,
		AccrualAmount:    0,
		IsActive:         true,
	})
	if err != nil {
		t.Fatalf("CreateLeaveType zero allowance: %v", err)
	}
	t.Cleanup(func() {
		_, _ = db.ExecContext(ctx, "DELETE FROM hr_leave_requests WHERE employee_id = ?", employeeID)
		_, _ = db.ExecContext(ctx, "DELETE FROM hr_leave_balances WHERE employee_id = ?", employeeID)
		_, _ = db.ExecContext(ctx, "DELETE FROM hr_leave_types WHERE id IN (?, ?)", lt.ID, unpaidNoAllowance.ID)
		_, _ = db.ExecContext(ctx, "DELETE FROM hr_employees WHERE id = ?", employeeID)
	})

	const employeeUserID = int64(9201)
	svc := &Service{
		repo: repo,
		permissions: mappedLeavePermissions{
			employees: map[int64]int64{employeeUserID: employeeID},
		},
	}
	empCtx := dashHRContext(employeeUserID, false, "hr:time_off:request")

	// Request leave on 15 Jan of next year with no pre-existing next-year balance row.
	janDate := fmt.Sprintf("%d-01-15", nextYear)
	created, err := svc.CreateLeaveRequest(empCtx, ownerID, employeeUserID, domain.LeaveRequestRecord{
		EmployeeID:  employeeID,
		LeaveTypeID: lt.ID,
		StartDate:   janDate,
		EndDate:     janDate,
		Notes:       "Next year family appointment",
	})
	if err != nil {
		t.Fatalf("CreateLeaveRequest next year: %v", err)
	}
	if created.ID <= 0 || created.TotalDays != 1 {
		t.Fatalf("created request = %+v, want positive id and 1 day", created)
	}

	balances, err := svc.GetLeaveBalances(empCtx, ownerID, employeeUserID, employeeID, nextYear)
	if err != nil {
		t.Fatalf("GetLeaveBalances(%d): %v", nextYear, err)
	}
	var nextYearBal *domain.LeaveBalanceRecord
	for i := range balances {
		if balances[i].LeaveTypeID == lt.ID {
			nextYearBal = &balances[i]
			break
		}
	}
	if nextYearBal == nil {
		t.Fatalf("missing next-year balance for leave type %d", lt.ID)
	}
	if nextYearBal.EntitledDays != 15 || nextYearBal.PendingDays != 1 || nextYearBal.UsedDays != 0 {
		t.Fatalf("next-year balance = entitled %.2f pending %.2f used %.2f, want 15 / 1 / 0",
			nextYearBal.EntitledDays, nextYearBal.PendingDays, nextYearBal.UsedDays)
	}

	// Running January accrual for nextYear must not double-grant the annual allowance.
	if err := svc.accrueForOwner(ctx, ownerID, nextYear, 1); err != nil {
		t.Fatalf("accrueForOwner next year: %v", err)
	}
	afterAccrual, err := repo.ListLeaveBalances(ctx, ownerID, employeeID, nextYear)
	if err != nil {
		t.Fatalf("ListLeaveBalances after accrual: %v", err)
	}
	for _, b := range afterAccrual {
		if b.LeaveTypeID == lt.ID && b.EntitledDays != 15 {
			t.Fatalf("entitled days after January accrual = %.2f, want 15 (no double-grant)", b.EntitledDays)
		}
	}

	// A leave type with zero yearly allowance returns ErrInsufficientLeaveBalance, not ErrLeaveBalanceNotFound.
	_, err = svc.CreateLeaveRequest(empCtx, ownerID, employeeUserID, domain.LeaveRequestRecord{
		EmployeeID:  employeeID,
		LeaveTypeID: unpaidNoAllowance.ID,
		StartDate:   fmt.Sprintf("%d-02-10", nextYear),
		EndDate:     fmt.Sprintf("%d-02-10", nextYear),
	})
	if !errors.Is(err, domain.ErrInsufficientLeaveBalance) {
		t.Fatalf("zero-allowance request error = %v, want ErrInsufficientLeaveBalance", err)
	}
}
