package memory_test

import (
	"context"
	"fmt"
	"testing"

	"github.com/voxire/onion/internal/modules/caret/memory"
	"github.com/voxire/onion/internal/testutil"
)

func TestEraseUserDataDeletesCaretHistory(t *testing.T) {
	db := testutil.OpenDB(t)
	ctx := context.Background()
	const erased, kept int64 = 9_998_161, 9_998_162
	tables := []string{
		"caret_reply_feedback",
		"conversation_messages",
		"conversation_summaries",
		"chat_sessions",
		"user_memory",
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
		session := fmt.Sprintf("erasure-test-%d", userID)
		for _, seed := range []struct {
			query string
			args  []any
		}{
			{`INSERT INTO chat_sessions (user_id, session_id) VALUES (?, ?)`, []any{userID, session}},
			{`INSERT INTO conversation_messages (session_id, user_id, role, content) VALUES (?, ?, 'user', 'hello')`, []any{session, userID}},
			{`INSERT INTO conversation_summaries (user_id, session_id, summary) VALUES (?, ?, 'greeting')`, []any{userID, session}},
			{`INSERT INTO caret_reply_feedback (user_id, session_id, message_id, rating, reason, prompt_excerpt, reply_excerpt) VALUES (?, ?, 1, 'up', '', '', '')`, []any{userID, session}},
			{"INSERT INTO user_memory (user_id, memory_type, `key`, value) VALUES (?, 'fact', 'name', 'Ada')", []any{userID}},
		} {
			if _, err := db.ExecContext(ctx, seed.query, seed.args...); err != nil {
				t.Fatalf("seed %q: %v", seed.query, err)
			}
		}
	}

	module := memory.NewModule(ctx, db)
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
		if n := count(kept); n != 1 {
			t.Errorf("%s has %d rows for the other user, want 1", table, n)
		}
	}
}
