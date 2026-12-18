package staff_test

import (
	"context"
	"testing"

	"github.com/voxire/onion/internal/modules/hr/staff"
	"github.com/voxire/onion/internal/testutil"
)

func TestEraseUserDataUnlinksStaffAndKeepsTheRecords(t *testing.T) {
	db := testutil.OpenDB(t)
	ctx := context.Background()
	const erased, kept int64 = 9_998_141, 9_998_142
	const marker = "hr-staff-erasure@example.test"
	purge := func() {
		_, _ = db.ExecContext(ctx, `DELETE FROM hr_staff WHERE email = ?`, marker)
	}
	purge()
	t.Cleanup(purge)
	for _, row := range [][2]int64{{1, erased}, {2, erased}, {1, kept}} {
		if _, err := db.ExecContext(ctx,
			`INSERT INTO hr_staff (owner_id, business_id, user_id, first_name, last_name, email, role, start_date) VALUES (?, ?, ?, 'Erasure', 'Test', ?, 'staff', '2026-01-01')`,
			row[0], row[0], row[1], marker); err != nil {
			t.Fatalf("seed: %v", err)
		}
	}

	module := staff.NewModule(ctx, db, nil)
	for run := 1; run <= 2; run++ {
		if err := module.EraseUserData(ctx, erased); err != nil {
			t.Fatalf("EraseUserData run %d: %v", run, err)
		}
	}
	count := func(where string, args ...any) int {
		var n int
		// #nosec G202 -- where is a test constant.
		if err := db.QueryRowContext(ctx, `SELECT COUNT(*) FROM hr_staff WHERE email = ? AND `+where, append([]any{marker}, args...)...).Scan(&n); err != nil {
			t.Fatalf("count: %v", err)
		}
		return n
	}
	if n := count(`user_id = ?`, erased); n != 0 {
		t.Errorf("erased user is still linked to %d staff records", n)
	}
	if n := count(`user_id IS NULL`); n != 2 {
		t.Errorf("unlinked staff records = %d, want both kept", n)
	}
	if n := count(`user_id = ?`, kept); n != 1 {
		t.Errorf("other user is linked to %d staff records, want 1", n)
	}
}
