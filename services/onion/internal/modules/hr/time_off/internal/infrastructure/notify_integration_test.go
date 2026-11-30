package infrastructure_test

import (
	"context"
	"testing"
	"time"

	"github.com/voxire/onion/internal/modules/hr/time_off/internal/application"
	"github.com/voxire/onion/internal/modules/hr/time_off/internal/domain"
	"github.com/voxire/onion/internal/modules/hr/time_off/internal/infrastructure"
	"github.com/voxire/onion/internal/testutil"
)

// Fixture accounts besides the owner (1001), who approves in these tests.
const (
	bobUser   = int64(1002)
	thirdUser = int64(1003)
)

type timeOffInbox struct {
	notices   []domain.TimeOffNotice
	resolved  []int64
	approvers []int64
}

func (b *timeOffInbox) Notify(_ context.Context, n domain.TimeOffNotice) error {
	b.notices = append(b.notices, n)
	return nil
}

func (b *timeOffInbox) Resolve(_ context.Context, _, requestID int64) error {
	b.resolved = append(b.resolved, requestID)
	return nil
}

func (b *timeOffInbox) Approvers(context.Context, int64) ([]int64, error) {
	return b.approvers, nil
}

func (b *timeOffInbox) take() []domain.TimeOffNotice {
	out := b.notices
	b.notices = nil
	return out
}

// insertStaff adds a staff record for userID (zero for none) and removes it,
// with its requests, after the test.
func insertStaff(t *testing.T, userID int64) int64 {
	t.Helper()
	db := testutil.OpenDB(t)
	ctx := context.Background()
	email := "time-off-" + time.Now().Format("150405.000000000") + "@test.local"
	result, err := db.ExecContext(ctx, `
		INSERT INTO hr_staff (owner_id, business_id, user_id, first_name, last_name, email, role, employment_type, status, start_date, apps)
		VALUES (?, ?, NULLIF(?, 0), 'Time', 'Off', ?, 'server', 'full_time', 'active', '2025-01-01', '[]')`,
		testutil.OwnerID, testutil.BusinessID, userID, email)
	if err != nil {
		t.Fatalf("insert staff: %v", err)
	}
	id, err := result.LastInsertId()
	if err != nil {
		t.Fatalf("staff id: %v", err)
	}
	t.Cleanup(func() {
		_, _ = db.ExecContext(ctx, "DELETE FROM hr_time_off_requests WHERE staff_id = ?", id)
		_, _ = db.ExecContext(ctx, "DELETE FROM hr_staff WHERE id = ?", id)
	})
	return id
}

func newTimeOff(t *testing.T, approvers ...int64) (*application.Service, *timeOffInbox) {
	t.Helper()
	svc := application.NewService(context.Background(), infrastructure.NewRepository(testutil.OpenDB(t)))
	inbox := &timeOffInbox{approvers: approvers}
	svc.SetNotifier(inbox)
	return svc, inbox
}

func submit(t *testing.T, svc *application.Service, filedBy, staffID int64) int64 {
	t.Helper()
	id, err := svc.SubmitTimeOffRequest(context.Background(), domain.TimeOffInput{
		OwnerID: filedBy, BusinessID: testutil.BusinessID, StaffID: staffID, Type: "vacation",
		StartDate: "2031-07-01", EndDate: "2031-07-03", DaysCount: 3, Reason: "Family wedding",
	})
	if err != nil {
		t.Fatalf("SubmitTimeOffRequest: %v", err)
	}
	return id
}

func TestTimeOffAsksTheApproversAndTellsThePersonTheDecision(t *testing.T) {
	staff := insertStaff(t, bobUser)
	svc, inbox := newTimeOff(t, testutil.OwnerID, bobUser, thirdUser)
	ctx := context.Background()

	id := submit(t, svc, bobUser, staff)
	asked := inbox.take()
	if len(asked) != 1 {
		t.Fatalf("notices = %+v, want one request", asked)
	}
	n := asked[0]
	// Bob can approve time off too, but never his own.
	if n.Event != domain.TimeOffRequested || n.RequestID != id || !n.NeedsAction || n.ActorID != bobUser ||
		n.Type != "Vacation" || n.StartDate != "2031-07-01" || n.EndDate != "2031-07-03" || n.Reason != "Family wedding" ||
		len(n.Recipients) != 2 || n.Recipients[0] != testutil.OwnerID || n.Recipients[1] != thirdUser {
		t.Fatalf("request notice = %+v", n)
	}

	err := svc.ApproveTimeOffRequest(ctx, testutil.BusinessID, domain.TimeOffApprovalInput{
		ID: id, Status: "rejected", ApprovedBy: testutil.OwnerID, Notes: "Short that week",
	})
	if err != nil {
		t.Fatalf("ApproveTimeOffRequest: %v", err)
	}
	if len(inbox.resolved) != 1 || inbox.resolved[0] != id {
		t.Fatalf("resolved = %v, want the request's approvals cleared", inbox.resolved)
	}
	decided := inbox.take()
	if len(decided) != 1 || decided[0].Event != domain.TimeOffRejected || decided[0].ActorID != testutil.OwnerID ||
		decided[0].Reason != "Short that week" || decided[0].NeedsAction ||
		len(decided[0].Recipients) != 1 || decided[0].Recipients[0] != bobUser {
		t.Fatalf("decision notice = %+v", decided)
	}

	// A request that was already decided tells nobody again.
	if err := svc.ApproveTimeOffRequest(ctx, testutil.BusinessID, domain.TimeOffApprovalInput{ID: id, Status: "approved", ApprovedBy: thirdUser}); err == nil {
		t.Fatal("a decided request was decided again")
	}
	if got := inbox.take(); len(got) != 0 {
		t.Fatalf("told %+v", got)
	}
}

func TestTimeOffFiledByAManagerReadsAsTheStaffMembersOwn(t *testing.T) {
	staff := insertStaff(t, bobUser)
	svc, inbox := newTimeOff(t, testutil.OwnerID, thirdUser)
	id := submit(t, svc, thirdUser, staff)
	asked := inbox.take()
	// The manager who filed it is not asked to approve it.
	if len(asked) != 1 || asked[0].ActorID != bobUser || len(asked[0].Recipients) != 1 || asked[0].Recipients[0] != testutil.OwnerID {
		t.Fatalf("request notice = %+v", asked)
	}

	err := svc.ApproveTimeOffRequest(context.Background(), testutil.BusinessID, domain.TimeOffApprovalInput{
		ID: id, Status: "approved", ApprovedBy: testutil.OwnerID, Notes: "Enjoy",
	})
	if err != nil {
		t.Fatalf("ApproveTimeOffRequest: %v", err)
	}
	approved := inbox.take()
	// An approval quotes no note.
	if len(approved) != 1 || approved[0].Event != domain.TimeOffApproved || approved[0].Reason != "" || approved[0].Recipients[0] != bobUser {
		t.Fatalf("approval notice = %+v", approved)
	}
}

func TestTimeOffForStaffWithoutAnAccount(t *testing.T) {
	staff := insertStaff(t, 0)
	svc, inbox := newTimeOff(t, testutil.OwnerID, thirdUser)
	id := submit(t, svc, testutil.OwnerID, staff)
	asked := inbox.take()
	// Whoever filed it asks; the decision reaches nobody, as nobody can read it.
	if len(asked) != 1 || asked[0].ActorID != testutil.OwnerID || len(asked[0].Recipients) != 1 || asked[0].Recipients[0] != thirdUser {
		t.Fatalf("request notice = %+v", asked)
	}
	if err := svc.ApproveTimeOffRequest(context.Background(), testutil.BusinessID, domain.TimeOffApprovalInput{ID: id, Status: "approved", ApprovedBy: thirdUser}); err != nil {
		t.Fatalf("ApproveTimeOffRequest: %v", err)
	}
	if got := inbox.take(); len(got) != 0 || len(inbox.resolved) != 1 {
		t.Fatalf("told %+v, resolved %v", got, inbox.resolved)
	}
}

func TestTimeOffWithNobodyToApproveAsksNobody(t *testing.T) {
	staff := insertStaff(t, bobUser)
	svc, inbox := newTimeOff(t, bobUser)
	submit(t, svc, bobUser, staff)
	if got := inbox.take(); len(got) != 0 {
		t.Fatalf("told %+v", got)
	}
}
