package hr_core_test

import (
	"context"
	"testing"

	"github.com/voxire/onion/internal/modules/hr/hr_core"
	"github.com/voxire/onion/internal/testutil"
)

func TestEraseUserDataUnlinksEmployeeAndKeepsTheRecord(t *testing.T) {
	db := testutil.OpenDB(t)
	ctx := context.Background()
	const erased, kept int64 = 9_998_131, 9_998_132
	const marker = "hr-core-erasure@example.test"
	purge := func() {
		_, _ = db.ExecContext(ctx, `DELETE FROM hr_employees WHERE email = ?`, marker)
	}
	purge()
	t.Cleanup(purge)
	// hr_employees.user_id is unique, so an account links to one record.
	for _, row := range [][2]int64{{1, erased}, {2, kept}} {
		if _, err := db.ExecContext(ctx,
			`INSERT INTO hr_employees (owner_id, business_id, user_id, first_name, last_name, email) VALUES (?, ?, ?, 'Erasure', 'Test', ?)`,
			row[0], row[0], row[1], marker); err != nil {
			t.Fatalf("seed: %v", err)
		}
	}

	module := hr_core.NewModule(ctx, db)
	for run := 1; run <= 2; run++ {
		if err := module.EraseUserData(ctx, erased); err != nil {
			t.Fatalf("EraseUserData run %d: %v", run, err)
		}
	}
	count := func(where string, args ...any) int {
		var n int
		// #nosec G202 -- where is a test constant.
		if err := db.QueryRowContext(ctx, `SELECT COUNT(*) FROM hr_employees WHERE email = ? AND `+where, append([]any{marker}, args...)...).Scan(&n); err != nil {
			t.Fatalf("count: %v", err)
		}
		return n
	}
	if n := count(`user_id = ?`, erased); n != 0 {
		t.Errorf("erased user is still linked to %d employee records", n)
	}
	if n := count(`user_id IS NULL`); n != 1 {
		t.Errorf("unlinked employee records = %d, want the record kept", n)
	}
	if n := count(`user_id = ?`, kept); n != 1 {
		t.Errorf("other user is linked to %d employee records, want 1", n)
	}
}
