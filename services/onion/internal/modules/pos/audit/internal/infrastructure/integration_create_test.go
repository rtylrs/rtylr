package infrastructure_test

import (
	"context"
	"testing"
	"time"

	"github.com/voxire/onion/internal/modules/pos/audit/internal/domain"
	"github.com/voxire/onion/internal/modules/pos/audit/internal/infrastructure"
	"github.com/voxire/onion/internal/testutil"
)

func TestCreateAuditLog_BranchIDPersisted(t *testing.T) {
	db := testutil.OpenDB(t)
	repo := infrastructure.NewRepository(db)
	ctx := context.Background()

	input := domain.AuditLogInput{
		BusinessID: fixtureBusinessID,
		BranchID:   fixtureBranchID,
		EmployeeID: fixtureEmployeeID,
		Action:     "branch_id_check",
		EntityType: "branch",
	}
	id, err := repo.Create(ctx, input)
	if err != nil {
		t.Fatalf("Create error: %v", err)
	}
	t.Cleanup(func() {
		db.ExecContext(ctx, "DELETE FROM pos_audit_logs WHERE id = ?", id)
	})

	logs, err := repo.List(ctx, domain.AuditLogFilter{BusinessID: fixtureBusinessID})
	if err != nil {
		t.Fatalf("List error: %v", err)
	}
	for _, l := range logs {
		if l.ID == id {
			if l.BranchID != fixtureBranchID {
				t.Errorf("BranchID mismatch: got %d, want %d", l.BranchID, fixtureBranchID)
			}
			return
		}
	}
	t.Errorf("log id=%d not found", id)
}

func TestCreateAuditLog_ReturnsPositiveID(t *testing.T) {
	db := testutil.OpenDB(t)
	repo := infrastructure.NewRepository(db)
	ctx := context.Background()

	id, err := repo.Create(ctx, domain.AuditLogInput{
		BusinessID: fixtureBusinessID,
		BranchID:   fixtureBranchID,
		EmployeeID: fixtureEmployeeID,
		Action:     "positive_id_check",
		EntityType: "misc",
	})
	if err != nil {
		t.Fatalf("Create error: %v", err)
	}
	t.Cleanup(func() {
		db.ExecContext(ctx, "DELETE FROM pos_audit_logs WHERE id = ?", id)
	})
	if id <= 0 {
		t.Fatalf("expected positive ID, got %d", id)
	}
}

// TestListAuditLogs_RangeIncludesFromAndExcludesTo: a line written at the
// range's first instant is in it, one written at its end is not, so a day's
// range never repeats a line from the next.
func TestListAuditLogs_RangeIncludesFromAndExcludesTo(t *testing.T) {
	db := testutil.OpenDB(t)
	repo := infrastructure.NewRepository(db)
	ctx := context.Background()

	const action = "range_bounds_test"
	res, err := db.ExecContext(ctx, `
		INSERT INTO pos_audit_log (business_id, branch_id, employee_id, action, entity_type, created_at)
		VALUES (?, ?, ?, ?, 'misc', '2026-03-15 09:00:00')`,
		fixtureBusinessID, fixtureBranchID, fixtureEmployeeID, action)
	if err != nil {
		t.Fatalf("insert audit row: %v", err)
	}
	id, err := res.LastInsertId()
	if err != nil {
		t.Fatalf("audit row id: %v", err)
	}
	t.Cleanup(func() {
		_, _ = db.ExecContext(context.Background(), "DELETE FROM pos_audit_log WHERE id = ?", id)
	})

	actionFilter := action
	at := time.Date(2026, 3, 15, 9, 0, 0, 0, time.UTC)
	cases := []struct {
		name     string
		from, to time.Time
		want     bool
	}{
		{"starts at the line", at, at.Add(time.Hour), true},
		{"ends at the line", at.Add(-time.Hour), at, false},
		{"ends just after the line", at.Add(-time.Hour), at.Add(time.Second), true},
	}
	for _, tc := range cases {
		logs, err := repo.List(ctx, domain.AuditLogFilter{
			BusinessID: fixtureBusinessID,
			Action:     &actionFilter,
			From:       tc.from,
			To:         tc.to,
		})
		if err != nil {
			t.Fatalf("%s: List error: %v", tc.name, err)
		}
		found := false
		for _, l := range logs {
			if l.ID == id {
				found = true
			}
		}
		if found != tc.want {
			t.Errorf("%s: line found = %v, want %v", tc.name, found, tc.want)
		}
	}
}

func TestListAuditLogs_DateRangeIncludesCreatedRow(t *testing.T) {
	db := testutil.OpenDB(t)
	repo := infrastructure.NewRepository(db)
	ctx := context.Background()

	id, err := repo.Create(ctx, domain.AuditLogInput{
		BusinessID: fixtureBusinessID,
		BranchID:   fixtureBranchID,
		EmployeeID: fixtureEmployeeID,
		Action:     "date_range_test",
		EntityType: "misc",
	})
	if err != nil {
		t.Fatalf("Create error: %v", err)
	}
	t.Cleanup(func() {
		db.ExecContext(ctx, "DELETE FROM pos_audit_logs WHERE id = ?", id)
	})

	logs, err := repo.List(ctx, domain.AuditLogFilter{
		BusinessID: fixtureBusinessID,
		From:       time.Date(2026, 1, 1, 0, 0, 0, 0, time.UTC),
		To:         time.Date(2100, 1, 1, 0, 0, 0, 0, time.UTC),
	})
	if err != nil {
		t.Fatalf("List error: %v", err)
	}
	var found bool
	for _, l := range logs {
		if l.ID == id {
			found = true
			break
		}
	}
	if !found {
		t.Errorf("inserted log id=%d not found in wide date-range filter", id)
	}
}
