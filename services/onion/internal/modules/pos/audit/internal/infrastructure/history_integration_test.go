package infrastructure_test

import (
	"context"
	"database/sql"
	"encoding/json"
	"fmt"
	"testing"
	"time"

	"github.com/voxire/onion/internal/modules/pos/audit/internal/application"
	"github.com/voxire/onion/internal/modules/pos/audit/internal/domain"
	"github.com/voxire/onion/internal/modules/pos/audit/internal/infrastructure"
	"github.com/voxire/onion/internal/platform/poshistory"
	"github.com/voxire/onion/internal/testutil"
)

// Two synthetic businesses that own nothing else in the test database.
const (
	historyBusinessA int64 = 9300101
	historyBusinessB int64 = 9300102
)

type historyRow struct {
	businessID, branchID, employeeID int64
	sessionID, posUserID, recorder   sql.NullInt64
	correctsID                       sql.NullInt64
	reason, note                     string
	before, after                    sql.NullString
}

func historyRows(t *testing.T, db *sql.DB, key string) []historyRow {
	t.Helper()
	rows, err := db.Query(`SELECT business_id, branch_id, employee_id, session_id, pos_user_id, recorded_by_user_id,
		corrects_id, reason, note, before_state, after_state
		FROM pos_audit_log WHERE history_key = ? ORDER BY business_id`, key)
	if err != nil {
		t.Fatal(err)
	}
	defer rows.Close()
	var out []historyRow
	for rows.Next() {
		var r historyRow
		if err := rows.Scan(&r.businessID, &r.branchID, &r.employeeID, &r.sessionID, &r.posUserID, &r.recorder,
			&r.correctsID, &r.reason, &r.note, &r.before, &r.after); err != nil {
			t.Fatal(err)
		}
		out = append(out, r)
	}
	if err := rows.Err(); err != nil {
		t.Fatal(err)
	}
	return out
}

func newHistory(t *testing.T) (*application.Service, *sql.DB, string) {
	t.Helper()
	// Connect like the API: an empty before state must still land as NULL.
	db := testutil.OpenDBLikeAPI(t)
	key := fmt.Sprintf("history-test:%d", time.Now().UnixNano())
	t.Cleanup(func() {
		if _, err := db.Exec(`DELETE FROM pos_audit_log WHERE history_key = ?`, key); err != nil {
			t.Errorf("cleanup: %v", err)
		}
	})
	return application.NewService(context.Background(), infrastructure.NewRepository(db)), db, key
}

func historyEvent(businessID int64, key string) poshistory.Event {
	session, posUser, entity := int64(51), int64(52), int64(53)
	return poshistory.Event{
		BusinessID: businessID, BranchID: 3001, SessionID: &session, EmployeeID: 3601,
		PosUserID: &posUser, RecordedByUserID: 3602,
		Action: poshistory.ActionRegisterEntryRecorded, EntityType: poshistory.EntityRegisterEntry, EntityID: &entity,
		Reason: "counted twice", Note: "fixed at close",
		After: map[string]string{"amount": "12.50"},
		Key:   key,
	}
}

// TestHistoryRecordsEveryField: a line stores who, where, why and the
// record after; a new record has no before state.
func TestHistoryRecordsEveryField(t *testing.T) {
	history, db, key := newHistory(t)
	if err := history.Record(context.Background(), historyEvent(historyBusinessA, key)); err != nil {
		t.Fatalf("record: %v", err)
	}
	rows := historyRows(t, db, key)
	if len(rows) != 1 {
		t.Fatalf("%d rows, want 1", len(rows))
	}
	r := rows[0]
	if r.sessionID.Int64 != 51 || r.posUserID.Int64 != 52 || r.recorder.Int64 != 3602 || r.employeeID != 3601 {
		t.Fatalf("row = %+v, want session 51, PIN user 52, device 3602, employee 3601", r)
	}
	if r.reason != "counted twice" || r.note != "fixed at close" || r.before.Valid {
		t.Fatalf("reason %q note %q before %v", r.reason, r.note, r.before)
	}
	var after map[string]string
	if err := json.Unmarshal([]byte(r.after.String), &after); err != nil || after["amount"] != "12.50" {
		t.Fatalf("after = %q (%v), want amount 12.50", r.after.String, err)
	}
}

// TestHistoryRetryNeverChangesALine: the same event again leaves the first
// line exactly as it was, even when the retry carries other values.
func TestHistoryRetryNeverChangesALine(t *testing.T) {
	history, db, key := newHistory(t)
	first := historyEvent(historyBusinessA, key)
	if err := history.Record(context.Background(), first); err != nil {
		t.Fatal(err)
	}
	retry := first
	retry.Reason = "rewritten"
	retry.After = map[string]string{"amount": "99.00"}
	if err := history.Record(context.Background(), retry); err != nil {
		t.Fatalf("retry: %v", err)
	}
	rows := historyRows(t, db, key)
	if len(rows) != 1 || rows[0].reason != "counted twice" {
		t.Fatalf("rows = %+v, want the first line unchanged", rows)
	}
	var after map[string]string
	if err := json.Unmarshal([]byte(rows[0].after.String), &after); err != nil || after["amount"] != "12.50" {
		t.Fatalf("after = %q, want the first line's 12.50", rows[0].after.String)
	}
}

// TestHistoryKeysBelongToOneBusiness: the same key in two businesses is two
// lines, and each business lists only its own.
func TestHistoryKeysBelongToOneBusiness(t *testing.T) {
	history, db, key := newHistory(t)
	ctx := context.Background()
	if err := history.Record(ctx, historyEvent(historyBusinessA, key)); err != nil {
		t.Fatal(err)
	}
	if err := history.Record(ctx, historyEvent(historyBusinessB, key)); err != nil {
		t.Fatal(err)
	}
	rows := historyRows(t, db, key)
	if len(rows) != 2 || rows[0].businessID != historyBusinessA || rows[1].businessID != historyBusinessB {
		t.Fatalf("rows = %+v, want one line in each business", rows)
	}
	repo := infrastructure.NewRepository(db)
	for _, business := range []int64{historyBusinessA, historyBusinessB} {
		logs, err := repo.List(ctx, listFilter(business))
		if err != nil {
			t.Fatal(err)
		}
		for _, l := range logs {
			if l.BusinessID != business {
				t.Fatalf("business %d listed a line of business %d", business, l.BusinessID)
			}
		}
		if len(logs) == 0 {
			t.Fatalf("business %d lists none of its lines", business)
		}
	}
}

func listFilter(businessID int64) domain.AuditLogFilter {
	return domain.AuditLogFilter{BusinessID: businessID, Limit: 100}
}

// TestHistoryAfterReadsOnlyTheBusinessLine: the lookup a retry uses finds a
// line's after state in its own business only.
func TestHistoryAfterReadsOnlyTheBusinessLine(t *testing.T) {
	history, _, key := newHistory(t)
	ctx := context.Background()
	if err := history.Record(ctx, historyEvent(historyBusinessA, key)); err != nil {
		t.Fatal(err)
	}
	after, found, err := history.After(ctx, historyBusinessA, key)
	if err != nil || !found {
		t.Fatalf("own line: found %t, %v", found, err)
	}
	var state map[string]string
	if err := json.Unmarshal(after, &state); err != nil || state["amount"] != "12.50" {
		t.Fatalf("after = %s (%v), want amount 12.50", after, err)
	}
	if _, found, err := history.After(ctx, historyBusinessB, key); err != nil || found {
		t.Fatalf("another business found A's line: %t, %v", found, err)
	}
	if _, found, err := history.After(ctx, historyBusinessA, key+":missing"); err != nil || found {
		t.Fatalf("a missing key: found %t, %v", found, err)
	}
}

// TestHistoryLinksTheLineItCorrects: a line named by its key is found in the
// same business only, and a missing one leaves no link.
func TestHistoryLinksTheLineItCorrects(t *testing.T) {
	history, db, key := newHistory(t)
	ctx := context.Background()
	if err := history.Record(ctx, historyEvent(historyBusinessA, key)); err != nil {
		t.Fatal(err)
	}
	link := func(businessID int64, corrects string) (line, linked sql.NullInt64) {
		t.Helper()
		correction := historyEvent(businessID, key+":correction:"+corrects)
		correction.CorrectsKey = corrects
		t.Cleanup(func() { _, _ = db.Exec(`DELETE FROM pos_audit_log WHERE history_key = ?`, correction.Key) })
		if err := history.Record(ctx, correction); err != nil {
			t.Fatal(err)
		}
		if err := db.QueryRow(`SELECT (SELECT id FROM pos_audit_log WHERE business_id = ? AND history_key = ?), corrects_id
			FROM pos_audit_log WHERE business_id = ? AND history_key = ?`, businessID, corrects, businessID, correction.Key).Scan(&line, &linked); err != nil {
			t.Fatal(err)
		}
		return line, linked
	}
	if line, linked := link(historyBusinessA, key); !line.Valid || linked != line {
		t.Fatalf("linked to %v, want %v", linked, line)
	}
	if _, linked := link(historyBusinessB, key); linked.Valid {
		t.Fatalf("another business linked A's line %d", linked.Int64)
	}
	if _, linked := link(historyBusinessA, key+":missing"); linked.Valid {
		t.Fatalf("linked a missing line to %d", linked.Int64)
	}
}
