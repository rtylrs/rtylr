package application

import (
	"context"
	"database/sql"
	"errors"
	"fmt"
	"testing"
	"time"

	"github.com/voxire/onion/internal/modules/hr/hr_leave/internal/domain"
	"github.com/voxire/onion/internal/modules/hr/hr_leave/internal/infrastructure"
	"github.com/voxire/onion/internal/testutil"
)

const (
	retestRequesterID = 994401
	retestColleagueID = 994402
	retestCallerUser  = 994901
)

type leaveRetestFixture struct {
	db   *sql.DB
	repo *infrastructure.Repository
	lt   *domain.LeaveTypeRecord
}

// newLeaveRetestFixture creates two employees with names, and one annual
// leave type granting 21 days a year.
func newLeaveRetestFixture(t *testing.T) leaveRetestFixture {
	t.Helper()
	db := testutil.OpenDB(t)
	repo := infrastructure.NewRepository(db)
	ctx := context.Background()
	for id, name := range map[int64][2]string{
		retestRequesterID: {"Rana", "Haddad"},
		retestColleagueID: {"Karim", "Saleh"},
	} {
		if _, err := db.ExecContext(ctx,
			`INSERT INTO hr_employees (id, owner_id, business_id, user_id, first_name, last_name, email)
			 VALUES (?, ?, ?, ?, ?, ?, ?)`,
			id, testutil.OwnerID, testutil.OwnerID, id+500, name[0], name[1], fmt.Sprintf("leave-%d@example.invalid", id),
		); err != nil {
			t.Fatalf("insert employee %d: %v", id, err)
		}
	}
	lt, err := repo.CreateLeaveType(ctx, testutil.OwnerID, domain.LeaveTypeRecord{
		Name: fmt.Sprintf("Annual Leave %d", time.Now().UnixNano()), IsActive: true,
		AccrualRule: domain.AccrualRuleAnnual, AccrualAmount: 21,
	})
	if err != nil {
		t.Fatalf("CreateLeaveType: %v", err)
	}
	t.Cleanup(func() {
		_, _ = db.ExecContext(ctx, "DELETE FROM hr_leave_requests WHERE employee_id IN (?, ?)", retestRequesterID, retestColleagueID)
		_, _ = db.ExecContext(ctx, "DELETE FROM hr_leave_balances WHERE employee_id IN (?, ?)", retestRequesterID, retestColleagueID)
		_, _ = db.ExecContext(ctx, "DELETE FROM hr_leave_types WHERE id = ?", lt.ID)
		_, _ = db.ExecContext(ctx, "DELETE FROM hr_employees WHERE id IN (?, ?)", retestRequesterID, retestColleagueID)
	})
	return leaveRetestFixture{db: db, repo: repo, lt: lt}
}

func (f leaveRetestFixture) request(t *testing.T, employeeID int64, start, end, notes string) {
	t.Helper()
	ctx := context.Background()
	year := int32(time.Now().UTC().Year())
	if err := f.repo.UpsertLeaveBalance(ctx, testutil.OwnerID, domain.LeaveBalanceRecord{
		EmployeeID: employeeID, LeaveTypeID: f.lt.ID, Year: year, EntitledDays: 21, LastAccrualMonth: 12,
	}); err != nil {
		t.Fatalf("UpsertLeaveBalance: %v", err)
	}
	if _, err := f.repo.CreateLeaveRequestWithBalance(ctx, testutil.OwnerID, domain.LeaveRequestRecord{
		EmployeeID: employeeID, LeaveTypeID: f.lt.ID, StartDate: start, EndDate: end, TotalDays: 1,
		Notes: notes, Status: domain.LeaveStatusPending,
	}, []domain.LeaveDayAllocation{{Year: year, Days: 1}}, nil); err != nil {
		t.Fatalf("CreateLeaveRequestWithBalance: %v", err)
	}
}

func retestDay(offset int) string {
	return time.Date(time.Now().UTC().Year(), time.December, 1+offset, 0, 0, 0, 0, time.UTC).Format("2006-01-02")
}

func TestLeaveListsCarryTheEmployeeName(t *testing.T) {
	f := newLeaveRetestFixture(t)
	ctx := context.Background()
	f.request(t, retestRequesterID, retestDay(1), retestDay(1), "")

	svc := &Service{repo: f.repo, permissions: fakeLeavePermissionProvider{employeeID: retestRequesterID}}
	requests, _, err := svc.ListLeaveRequests(ctx, testutil.OwnerID, retestCallerUser, domain.ListLeaveRequestsParams{})
	if err != nil {
		t.Fatalf("ListLeaveRequests: %v", err)
	}
	if len(requests) != 1 || requests[0].EmployeeName != "Rana Haddad" {
		t.Fatalf("requests = %+v, want one named Rana Haddad", requests)
	}

	balances, err := f.repo.ListLeaveBalances(ctx, testutil.OwnerID, retestRequesterID, int32(time.Now().UTC().Year()))
	if err != nil {
		t.Fatalf("ListLeaveBalances: %v", err)
	}
	if len(balances) == 0 || balances[0].EmployeeName != "Rana Haddad" {
		t.Fatalf("balances = %+v, want named Rana Haddad", balances)
	}
}

func TestLeaveCalendarKeepsColleaguesNotesPrivate(t *testing.T) {
	f := newLeaveRetestFixture(t)
	ctx := context.Background()
	f.request(t, retestRequesterID, retestDay(2), retestDay(2), "own reason")
	f.request(t, retestColleagueID, retestDay(3), retestDay(3), "medical appointment")
	params := domain.LeaveCalendarParams{DateFrom: retestDay(0), DateTo: retestDay(10)}

	notesByEmployee := func(svc *Service) map[int64]string {
		t.Helper()
		requests, err := svc.GetLeaveCalendarForCaller(ctx, testutil.OwnerID, retestCallerUser, params)
		if err != nil {
			t.Fatalf("GetLeaveCalendarForCaller: %v", err)
		}
		notes := map[int64]string{}
		for _, r := range requests {
			if r.EmployeeID == retestRequesterID || r.EmployeeID == retestColleagueID {
				notes[r.EmployeeID] = r.Notes
				if r.EmployeeName == "" {
					t.Fatalf("calendar request for %d has no employee name", r.EmployeeID)
				}
			}
		}
		return notes
	}

	t.Run("an employee sees their own notes but not a colleague's", func(t *testing.T) {
		notes := notesByEmployee(&Service{repo: f.repo, permissions: fakeLeavePermissionProvider{employeeID: retestRequesterID}})
		if notes[retestRequesterID] != "own reason" || notes[retestColleagueID] != "" {
			t.Fatalf("notes = %v", notes)
		}
	})
	t.Run("an approver sees everyone's notes", func(t *testing.T) {
		notes := notesByEmployee(&Service{repo: f.repo, permissions: fakeLeavePermissionProvider{employeeID: retestRequesterID, canApprove: true}})
		if notes[retestColleagueID] != "medical appointment" {
			t.Fatalf("notes = %v", notes)
		}
	})
	t.Run("a caller with no employee record sees no notes", func(t *testing.T) {
		notes := notesByEmployee(&Service{repo: f.repo, permissions: fakeLeavePermissionProvider{employeeErr: errors.New("no employee")}})
		if notes[retestRequesterID] != "" || notes[retestColleagueID] != "" {
			t.Fatalf("notes = %v", notes)
		}
	})
	t.Run("the cached calendar is not changed by redaction", func(t *testing.T) {
		requests, err := (&Service{repo: f.repo}).GetLeaveCalendar(ctx, testutil.OwnerID, params)
		if err != nil {
			t.Fatalf("GetLeaveCalendar: %v", err)
		}
		for _, r := range requests {
			if r.EmployeeID == retestColleagueID && r.Notes != "medical appointment" {
				t.Fatalf("shared calendar lost the note: %+v", r)
			}
		}
	})
}

func TestRefusedRequestNamesTheLeaveTypeAndItsAllowance(t *testing.T) {
	f := newLeaveRetestFixture(t)
	ctx := context.Background()
	year := int32(time.Now().UTC().Year())
	if err := f.repo.UpsertLeaveBalance(ctx, testutil.OwnerID, domain.LeaveBalanceRecord{
		EmployeeID: retestRequesterID, LeaveTypeID: f.lt.ID, Year: year, EntitledDays: 21, UsedDays: 19, LastAccrualMonth: 12,
	}); err != nil {
		t.Fatalf("UpsertLeaveBalance: %v", err)
	}
	svc := &Service{repo: f.repo, permissions: fakeLeavePermissionProvider{employeeID: retestRequesterID}}

	_, err := svc.CreateLeaveRequest(ctx, testutil.OwnerID, retestCallerUser, domain.LeaveRequestRecord{
		EmployeeID: retestRequesterID, LeaveTypeID: f.lt.ID, StartDate: retestDay(4), EndDate: retestDay(8),
	})
	var refusal *domain.LeaveBalanceError
	if !errors.As(err, &refusal) || !errors.Is(err, domain.ErrInsufficientLeaveBalance) {
		t.Fatalf("err = %v, want a LeaveBalanceError for insufficient balance", err)
	}
	if refusal.LeaveTypeName != f.lt.Name || refusal.Year != year || refusal.EntitledDays != 21 ||
		refusal.RemainingDays != 2 || refusal.RequestedDays != 5 {
		t.Fatalf("refusal = %+v", refusal)
	}
}

func TestRefusedFutureYearRequestLeavesNoBalancesBehind(t *testing.T) {
	f := newLeaveRetestFixture(t)
	ctx := context.Background()
	nextYear := time.Now().UTC().Year() + 1
	svc := &Service{repo: f.repo, permissions: fakeLeavePermissionProvider{employeeID: retestRequesterID}}
	countRows := func() int {
		t.Helper()
		var n int
		if err := f.db.QueryRowContext(ctx,
			"SELECT COUNT(*) FROM hr_leave_balances WHERE employee_id = ? AND year = ?", retestRequesterID, nextYear,
		).Scan(&n); err != nil {
			t.Fatalf("count balances: %v", err)
		}
		return n
	}

	// 30 days asks for more than the 21-day allowance, so it is refused.
	_, err := svc.CreateLeaveRequest(ctx, testutil.OwnerID, retestCallerUser, domain.LeaveRequestRecord{
		EmployeeID: retestRequesterID, LeaveTypeID: f.lt.ID,
		StartDate: fmt.Sprintf("%d-03-01", nextYear), EndDate: fmt.Sprintf("%d-03-30", nextYear),
	})
	if !errors.Is(err, domain.ErrInsufficientLeaveBalance) {
		t.Fatalf("err = %v, want insufficient balance", err)
	}
	if n := countRows(); n != 0 {
		t.Fatalf("refused request left %d balance rows for %d", n, nextYear)
	}

	// A request that fits is accepted, with the yearly allowance granted.
	if _, err := svc.CreateLeaveRequest(ctx, testutil.OwnerID, retestCallerUser, domain.LeaveRequestRecord{
		EmployeeID: retestRequesterID, LeaveTypeID: f.lt.ID,
		StartDate: fmt.Sprintf("%d-03-02", nextYear), EndDate: fmt.Sprintf("%d-03-04", nextYear),
	}); err != nil {
		t.Fatalf("CreateLeaveRequest within the allowance: %v", err)
	}
	balance, err := f.repo.GetLeaveBalance(ctx, testutil.OwnerID, retestRequesterID, f.lt.ID, int32(nextYear))
	if err != nil {
		t.Fatalf("GetLeaveBalance: %v", err)
	}
	if balance.EntitledDays != 21 || balance.PendingDays != 3 {
		t.Fatalf("balance = %+v, want 21 entitled and 3 pending", balance)
	}
}
