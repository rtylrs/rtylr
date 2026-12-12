package workspaces_test

import (
	"context"
	"testing"

	"github.com/voxire/onion/internal/modules/flow/workspaces"
	"github.com/voxire/onion/internal/testutil"
)

func TestEraseUserDataRemovesFlowMembershipsAndPersonalState(t *testing.T) {
	db := testutil.OpenDB(t)
	ctx := context.Background()
	const erased, kept int64 = 9_998_121, 9_998_122
	tables := []string{
		"flow_workspace_members",
		"flow_project_members",
		"flow_notifications",
		"flow_user_settings",
		"flow_task_focus_pins",
	}
	purge := func() {
		for _, table := range tables {
			// #nosec G202 -- table names are test constants.
			_, _ = db.ExecContext(ctx, `DELETE FROM `+table+` WHERE user_id IN (?, ?)`, erased, kept)
		}
	}
	purge()
	t.Cleanup(purge)
	for _, userID := range []int64{erased, kept} {
		for _, seed := range []string{
			`INSERT INTO flow_workspace_members (workspace_id, user_id) VALUES (998121, ?)`,
			`INSERT INTO flow_workspace_members (workspace_id, user_id) VALUES (998122, ?)`,
			`INSERT INTO flow_project_members (project_id, user_id) VALUES (998121, ?)`,
			`INSERT INTO flow_notifications (user_id, type, title) VALUES (?, 'mention', 'Erasure test')`,
			`INSERT INTO flow_user_settings (user_id) VALUES (?)`,
			`INSERT INTO flow_task_focus_pins (task_id, user_id) VALUES (998121, ?)`,
		} {
			if _, err := db.ExecContext(ctx, seed, userID); err != nil {
				t.Fatalf("seed %q: %v", seed, err)
			}
		}
	}

	module := workspaces.NewModule(ctx, db)
	for run := 1; run <= 2; run++ {
		if err := module.EraseUserData(ctx, erased); err != nil {
			t.Fatalf("EraseUserData run %d: %v", run, err)
		}
	}
	for _, table := range tables {
		count := func(userID int64) int {
			var n int
			// #nosec G202 -- table names are test constants.
			if err := db.QueryRowContext(ctx, `SELECT COUNT(*) FROM `+table+` WHERE user_id = ?`, userID).Scan(&n); err != nil {
				t.Fatalf("count %s: %v", table, err)
			}
			return n
		}
		if n := count(erased); n != 0 {
			t.Errorf("%s still has %d rows for the erased user", table, n)
		}
		if n := count(kept); n == 0 {
			t.Errorf("%s lost the other user's rows", table)
		}
	}
}
