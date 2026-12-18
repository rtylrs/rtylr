package notifications_test

import (
	"context"
	"testing"

	"github.com/voxire/onion/internal/modules/notifications"
	"github.com/voxire/onion/internal/testutil"
)

func TestEraseUserDataDeletesNotificationsInEveryBusiness(t *testing.T) {
	db := testutil.OpenDB(t)
	ctx := context.Background()
	const erased, kept int64 = 9_998_151, 9_998_152
	purge := func() {
		_, _ = db.ExecContext(ctx, `DELETE FROM hub_notifications WHERE user_id IN (?, ?)`, erased, kept)
	}
	purge()
	t.Cleanup(purge)
	for _, row := range [][2]int64{{1, erased}, {2, erased}, {1, kept}} {
		if _, err := db.ExecContext(ctx,
			`INSERT INTO hub_notifications (owner_id, business_id, user_id, title) VALUES (?, ?, ?, 'Erasure test')`,
			row[0], row[0], row[1]); err != nil {
			t.Fatalf("seed: %v", err)
		}
	}

	module := notifications.NewModule(ctx, db)
	for run := 1; run <= 2; run++ {
		if err := module.EraseUserData(ctx, erased); err != nil {
			t.Fatalf("EraseUserData run %d: %v", run, err)
		}
	}
	count := func(userID int64) int {
		var n int
		if err := db.QueryRowContext(ctx, `SELECT COUNT(*) FROM hub_notifications WHERE user_id = ?`, userID).Scan(&n); err != nil {
			t.Fatalf("count: %v", err)
		}
		return n
	}
	if n := count(erased); n != 0 {
		t.Errorf("erased user still has %d notifications", n)
	}
	if n := count(kept); n != 1 {
		t.Errorf("other user has %d notifications, want 1", n)
	}
}
