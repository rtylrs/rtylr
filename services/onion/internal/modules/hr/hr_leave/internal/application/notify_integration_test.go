package application

import (
	"context"
	"fmt"
	"slices"
	"testing"
	"time"

	"github.com/voxire/onion/internal/modules/hr/hr_leave/internal/domain"
	"github.com/voxire/onion/internal/modules/hr/hr_leave/internal/infrastructure"
	"github.com/voxire/onion/internal/testutil"
)

// Employees in these tests and the accounts they sign in with.
const (
	leaveRequester  = int64(4301)
	leaveApprover   = int64(4302)
	leaveColleague  = int64(4303)
	leaveNoAccount  = int64(4304)
	leaveSecondStep = int64(4305)
	leaveRole       = int64(77)
)

var leaveUsers = map[int64]int64{
	leaveRequester:  9301,
	leaveApprover:   9302,
	leaveColleague:  9303,
	leaveSecondStep: 9305,
}

// leavePeople answers as HR would: who each account is, who may approve, and
// who holds which role.
type leavePeople struct {
	approvers map[int64]bool
	roles     map[int64]int64
}

func (p leavePeople) GetEmployeeIDByUserID(_ context.Context, _, userID int64) (int64, error) {
	for employee, user := range leaveUsers {
		if user == userID {
			return employee, nil
		}
	}
	return 0, nil
}

func (p leavePeople) HasPermission(_ context.Context, _, employeeID int64, _ string) (bool, error) {
	return p.approvers[employeeID], nil
}

func (p leavePeople) HasRole(_ context.Context, _, employeeID, roleID int64) (bool, error) {
	return p.roles[employeeID] == roleID, nil
}

func (p leavePeople) ActiveEmployees(context.Context, int64) ([]domain.EmployeeRef, error) {
	refs := []domain.EmployeeRef{{ID: leaveNoAccount}}
	for employee, user := range leaveUsers {
		refs = append(refs, domain.EmployeeRef{ID: employee, UserID: user})
	}
	return refs, nil
}

func (p leavePeople) EmployeeUserID(_ context.Context, _, employeeID int64) (int64, error) {
	return leaveUsers[employeeID], nil
}

type leaveChain struct{ chain *domain.ApprovalChainInfo }

func (c leaveChain) GetApprovalChain(context.Context, int64, string) (*domain.ApprovalChainInfo, error) {
	return c.chain, nil
}

type leaveInbox struct {
	notices  []domain.LeaveNotice
	resolved []int64
}

func (b *leaveInbox) Notify(_ context.Context, n domain.LeaveNotice) error {
	slices.Sort(n.Recipients)
	b.notices = append(b.notices, n)
	return nil
}

func (b *leaveInbox) Resolve(_ context.Context, _, requestID int64) error {
	b.resolved = append(b.resolved, requestID)
	return nil
}

func (b *leaveInbox) last(t *testing.T) domain.LeaveNotice {
	t.Helper()
	if len(b.notices) == 0 {
		t.Fatal("nobody was told")
	}
	return b.notices[len(b.notices)-1]
}

func newLeaveFlow(t *testing.T, requiresApproval bool, chain *domain.ApprovalChainInfo) (*Service, *leaveInbox, *domain.LeaveTypeRecord) {
	t.Helper()
	db := testutil.OpenDB(t)
	repo := infrastructure.NewRepository(db)
	ctx := context.Background()
	lt, err := repo.CreateLeaveType(ctx, testutil.OwnerID, domain.LeaveTypeRecord{
		Name: fmt.Sprintf("Annual leave %d", time.Now().UnixNano()), RequiresApproval: requiresApproval, IsActive: true,
	})
	if err != nil {
		t.Fatalf("CreateLeaveType: %v", err)
	}
	if err := repo.UpsertLeaveBalance(ctx, testutil.OwnerID, domain.LeaveBalanceRecord{
		EmployeeID: leaveRequester, LeaveTypeID: lt.ID, Year: 2036, EntitledDays: 20,
	}); err != nil {
		t.Fatalf("UpsertLeaveBalance: %v", err)
	}
	t.Cleanup(func() {
		_, _ = db.ExecContext(ctx, "DELETE FROM hr_leave_requests WHERE leave_type_id = ?", lt.ID)
		_, _ = db.ExecContext(ctx, "DELETE FROM hr_leave_balances WHERE leave_type_id = ?", lt.ID)
		_, _ = db.ExecContext(ctx, "DELETE FROM hr_leave_types WHERE id = ?", lt.ID)
	})
	people := leavePeople{
		approvers: map[int64]bool{leaveApprover: true, leaveSecondStep: true, leaveNoAccount: true},
		roles:     map[int64]int64{leaveSecondStep: leaveRole},
	}
	inbox := &leaveInbox{}
	svc := NewService(ctx, repo, leaveChain{chain: chain}, people)
	svc.SetEmployees(people)
	svc.SetNotifier(inbox)
	return svc, inbox, lt
}

func (s *Service) requestLeave(t *testing.T, lt *domain.LeaveTypeRecord) *domain.LeaveRequestRecord {
	t.Helper()
	created, err := s.CreateLeaveRequest(context.Background(), testutil.OwnerID, leaveUsers[leaveRequester], domain.LeaveRequestRecord{
		EmployeeID: leaveRequester, LeaveTypeID: lt.ID, StartDate: "2036-03-02", EndDate: "2036-03-04",
	})
	if err != nil {
		t.Fatalf("CreateLeaveRequest: %v", err)
	}
	return created
}

func TestLeaveReachesWhoeverCanApproveAndThenThePersonWhoAsked(t *testing.T) {
	svc, inbox, lt := newLeaveFlow(t, false, nil)
	req := svc.requestLeave(t, lt)

	asked := inbox.last(t)
	if asked.Event != domain.LeaveRequested || !asked.NeedsAction {
		t.Fatalf("request notice = %+v", asked)
	}
	// Approvers with an account only: not the colleague without the
	// permission, not the approver without an account, never the requester.
	if !slices.Equal(asked.Recipients, []int64{leaveUsers[leaveApprover], leaveUsers[leaveSecondStep]}) {
		t.Fatalf("asked %v", asked.Recipients)
	}
	if asked.ActorID != leaveUsers[leaveRequester] || asked.LeaveType != lt.Name || asked.StartDate != "2036-03-02" || asked.EndDate != "2036-03-04" {
		t.Fatalf("request notice = %+v", asked)
	}

	if err := svc.ApproveLeave(context.Background(), testutil.OwnerID, req.ID, leaveUsers[leaveApprover]); err != nil {
		t.Fatalf("ApproveLeave: %v", err)
	}
	if !slices.Contains(inbox.resolved, req.ID) {
		t.Fatal("the approvals were not cleared once decided")
	}
	approved := inbox.last(t)
	if approved.Event != domain.LeaveApproved || approved.NeedsAction ||
		!slices.Equal(approved.Recipients, []int64{leaveUsers[leaveRequester]}) || approved.ActorID != leaveUsers[leaveApprover] {
		t.Fatalf("approval notice = %+v", approved)
	}
	if approved.LeaveType != lt.Name {
		t.Fatalf("approval names %q, want %q", approved.LeaveType, lt.Name)
	}
}

func TestEachApprovalStepIsAskedInTurnAndADeclineCarriesTheReason(t *testing.T) {
	chain := &domain.ApprovalChainInfo{TotalLevels: 2, Levels: []domain.ApprovalLevelInfo{
		{LevelOrder: 1, ApproverEmployeeID: leaveApprover},
		{LevelOrder: 2, ApproverRoleID: leaveRole},
	}}
	svc, inbox, lt := newLeaveFlow(t, true, chain)
	req := svc.requestLeave(t, lt)

	if got := inbox.last(t).Recipients; !slices.Equal(got, []int64{leaveUsers[leaveApprover]}) {
		t.Fatalf("first step asked %v, want only its approver", got)
	}

	if err := svc.ApproveLeave(context.Background(), testutil.OwnerID, req.ID, leaveUsers[leaveApprover]); err != nil {
		t.Fatalf("ApproveLeave (step 1): %v", err)
	}
	if !slices.Contains(inbox.resolved, req.ID) {
		t.Fatal("the first step's request was not cleared")
	}
	next := inbox.last(t)
	if next.Event != domain.LeaveRequested || !slices.Equal(next.Recipients, []int64{leaveUsers[leaveSecondStep]}) {
		t.Fatalf("second step notice = %+v", next)
	}
	// The person on leave is still the one asking.
	if next.ActorID != leaveUsers[leaveRequester] {
		t.Fatalf("second step names %d as asking", next.ActorID)
	}

	if err := svc.RejectLeave(context.Background(), testutil.OwnerID, req.ID, leaveUsers[leaveSecondStep], "We are short that week"); err != nil {
		t.Fatalf("RejectLeave: %v", err)
	}
	declined := inbox.last(t)
	if declined.Event != domain.LeaveRejected || declined.Reason != "We are short that week" ||
		!slices.Equal(declined.Recipients, []int64{leaveUsers[leaveRequester]}) {
		t.Fatalf("decline notice = %+v", declined)
	}
}

func TestWithdrawnLeaveClearsTheApprovals(t *testing.T) {
	svc, inbox, lt := newLeaveFlow(t, false, nil)
	req := svc.requestLeave(t, lt)
	if err := svc.CancelLeaveRequest(context.Background(), testutil.OwnerID, leaveUsers[leaveRequester], req.ID); err != nil {
		t.Fatalf("CancelLeaveRequest: %v", err)
	}
	if !slices.Contains(inbox.resolved, req.ID) {
		t.Fatal("a withdrawn request still waits on its approvers")
	}
}

func TestNobodyIsAskedWhileNoApprovalChainIsSetUp(t *testing.T) {
	svc, inbox, lt := newLeaveFlow(t, true, nil)
	svc.requestLeave(t, lt)
	if len(inbox.notices) != 0 {
		t.Fatalf("asked %+v, but nobody can approve without a chain", inbox.notices)
	}
}
