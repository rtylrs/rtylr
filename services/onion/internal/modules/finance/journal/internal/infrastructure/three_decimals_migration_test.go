package infrastructure

import (
	"context"
	"database/sql"
	"errors"
	"fmt"
	"os"
	"path/filepath"
	"strings"
	"testing"
	"time"

	"github.com/voxire/onion/internal/modules/finance/journal/internal/domain"
	"github.com/voxire/onion/internal/testutil"
)

const threeDecimalsMigration = "migration_20261215_journal_three_decimals.sql"

// scratchJournal copies the journal and event tables under unique names, with
// the lines in their old two place shape, so the migration can run against
// them without touching the tables other tests share.
type scratchJournal struct {
	lines, entries, events string
}

func newScratchJournal(t *testing.T, db *sql.DB) scratchJournal {
	t.Helper()
	suffix := time.Now().UnixNano()
	s := scratchJournal{
		lines:   fmt.Sprintf("zz_fjl_%d", suffix),
		entries: fmt.Sprintf("zz_fje_%d", suffix),
		events:  fmt.Sprintf("zz_pev_%d", suffix),
	}
	for _, stmt := range []string{
		"CREATE TABLE " + s.lines + " (id bigint NOT NULL AUTO_INCREMENT PRIMARY KEY, entry_id bigint NOT NULL, account_id bigint NOT NULL, debit decimal(15,2) DEFAULT '0.00', credit decimal(15,2) DEFAULT '0.00')",
		"CREATE TABLE " + s.entries + " LIKE finance_journal_entries",
		"CREATE TABLE " + s.events + " LIKE platform_events",
	} {
		if _, err := db.Exec(stmt); err != nil {
			t.Fatalf("%s: %v", stmt, err)
		}
	}
	t.Cleanup(func() {
		for _, table := range []string{s.lines, s.entries, s.events} {
			_, _ = db.Exec("DROP TABLE IF EXISTS " + table)
		}
	})
	return s
}

func (s scratchJournal) migrate(t *testing.T, db *sql.DB, run int) {
	t.Helper()
	raw, err := os.ReadFile(filepath.Join("..", "..", "..", "sql", threeDecimalsMigration))
	if err != nil {
		t.Fatalf("read migration: %v", err)
	}
	text := strings.NewReplacer(
		"finance_journal_lines", s.lines,
		"finance_journal_entries", s.entries,
		"platform_events", s.events,
	).Replace(string(raw))
	for _, stmt := range strings.Split(text, ";") {
		if trimmed := strings.TrimSpace(stmt); trimmed != "" && !isComment(trimmed) {
			if _, err := db.Exec(trimmed); err != nil {
				t.Fatalf("migration run %d failed on %q: %v", run, trimmed, err)
			}
		}
	}
}

func isComment(stmt string) bool {
	for _, line := range strings.Split(stmt, "\n") {
		if l := strings.TrimSpace(line); l != "" && !strings.HasPrefix(l, "--") {
			return false
		}
	}
	return true
}

func TestThreeDecimalsMigrationWidensTheLinesAndReplaysHeldFacts(t *testing.T) {
	db := testutil.OpenDB(t)
	s := newScratchJournal(t, db)
	const businessA, businessB = int64(991_500_001), int64(991_500_002)

	mustExec(t, db, "INSERT INTO "+s.lines+" (entry_id, account_id, debit, credit) VALUES (1, 1, '12.50', '0.00'), (1, 2, '0.00', '9999999999999.99')")
	// A held fact of business A, one already posted, another kind of fact, and
	// a held fact of business B whose entry id business A happens to have posted.
	mustExec(t, db, "INSERT INTO "+s.entries+" (owner_id, business_id, date, description, status, source_type, source_id) VALUES (?, ?, '2026-12-15', 'posted', 'posted', 'pos_register_entry', 702)", businessA, businessA)
	events := []struct {
		id         int64
		business   int64
		kind       string
		subject    int64
		wantReplay bool
	}{
		{1, businessA, "pos_register_entry_recorded", 701, true},
		{2, businessA, "pos_register_entry_recorded", 702, false},
		{3, businessA, "pos_order_completed", 703, false},
		{4, businessB, "pos_register_entry_recorded", 702, true},
	}
	for _, e := range events {
		subjectType := "pos_register_entry"
		if e.kind != "pos_register_entry_recorded" {
			subjectType = "pos_order"
		}
		mustExec(t, db, "INSERT INTO "+s.events+" (id, business_id, event_type, subject_type, subject_id, payload, dedupe_key, dispatched_at) VALUES (?, ?, ?, ?, ?, '{}', ?, CURRENT_TIMESTAMP)",
			e.id, e.business, e.kind, subjectType, e.subject, fmt.Sprintf("k-%d", e.id))
	}

	s.migrate(t, db, 1)
	s.migrate(t, db, 2)

	for _, column := range []string{"debit", "credit"} {
		var precision, scale int
		if err := db.QueryRow(`SELECT NUMERIC_PRECISION, NUMERIC_SCALE FROM information_schema.COLUMNS
			WHERE TABLE_SCHEMA = DATABASE() AND TABLE_NAME = ? AND COLUMN_NAME = ?`, s.lines, column).Scan(&precision, &scale); err != nil {
			t.Fatal(err)
		}
		if precision != 18 || scale != 3 {
			t.Fatalf("%s is decimal(%d,%d), want decimal(18,3)", column, precision, scale)
		}
	}
	var debit, credit string
	if err := db.QueryRow("SELECT debit, credit FROM "+s.lines+" WHERE account_id = 2").Scan(&debit, &credit); err != nil {
		t.Fatal(err)
	}
	if debit != "0.000" || credit != "9999999999999.990" {
		t.Fatalf("the largest old amount became %s / %s", debit, credit)
	}
	mustExec(t, db, "INSERT INTO "+s.lines+" (entry_id, account_id, debit) VALUES (2, 1, '1.235')")
	if err := db.QueryRow("SELECT debit FROM " + s.lines + " WHERE entry_id = 2").Scan(&debit); err != nil || debit != "1.235" {
		t.Fatalf("a dinar amount is stored as %q (%v), want 1.235", debit, err)
	}

	for _, e := range events {
		var dispatched sql.NullTime
		if err := db.QueryRow("SELECT dispatched_at FROM "+s.events+" WHERE id = ?", e.id).Scan(&dispatched); err != nil {
			t.Fatal(err)
		}
		if replayed := !dispatched.Valid; replayed != e.wantReplay {
			t.Errorf("event %d replayed = %v, want %v", e.id, replayed, e.wantReplay)
		}
	}
}

func TestAThirdDecimalWaitsUntilTheLinesKeepThreePlaces(t *testing.T) {
	db := testutil.OpenDB(t)
	s := newScratchJournal(t, db)
	repo := NewRepository(db)
	repo.linesTable = s.lines
	ctx := context.Background()

	src := domain.OperationalSource{Kind: domain.SourceRegisterEntry, ID: 1, OwnerID: 991_500_003, BusinessID: 991_500_003, Date: "2026-12-15", Amount: 1235}
	if _, err := repo.PostOperationalEntry(ctx, src, 1, 2); !errors.Is(err, ErrJournalKeepsTwoPlaces) {
		t.Fatalf("got %v, want ErrJournalKeepsTwoPlaces", err)
	}
	var n int
	if err := db.QueryRow("SELECT COUNT(*) FROM finance_journal_entries WHERE business_id = ?", src.BusinessID).Scan(&n); err != nil || n != 0 {
		t.Fatalf("wrote %d entries (%v) before refusing", n, err)
	}

	s.migrate(t, db, 1)
	if err := repo.requireThreePlaces(ctx); err != nil {
		t.Fatalf("after the migration: %v", err)
	}
	if !repo.threePlaces.Load() {
		t.Fatal("a widened table should be remembered")
	}
}

func mustExec(t *testing.T, db *sql.DB, query string, args ...any) {
	t.Helper()
	if _, err := db.Exec(query, args...); err != nil {
		t.Fatalf("%s: %v", query, err)
	}
}
