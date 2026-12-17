package api

import (
	"context"
	"database/sql"
	"encoding/json"
	"fmt"
	"net/http"
	"net/http/httptest"
	"strings"
	"testing"
	"time"
	"unicode/utf8"

	"github.com/voxire/onion/internal/modules/pos/audit"
	"github.com/voxire/onion/internal/modules/pos/cashmovements/internal/application"
	"github.com/voxire/onion/internal/modules/pos/cashmovements/internal/infrastructure"
	"github.com/voxire/onion/internal/platform/poshistory"
	"github.com/voxire/onion/internal/testutil"
	poscashv1 "github.com/voxire/voxie/gen/go/pos/cash/v1"
)

// tillHTTP posts Register entries over the contract's own route, as a till
// does, into the real POS History.
type tillHTTP struct {
	db  *sql.DB
	mux *http.ServeMux
}

func newTillHTTP(t *testing.T, tenants ...registerTenant) tillHTTP {
	t.Helper()
	db := testutil.OpenDB(t)
	cashAPI := NewCashAPI(application.NewService(context.Background(), infrastructure.NewRepository(db), usdBase))
	cashAPI.History = audit.NewModule(context.Background(), db).History()
	mux := http.NewServeMux()
	if err := poscashv1.RegisterCashServiceServer(cashAPI, poscashv1.WithMux(mux)); err != nil {
		t.Fatal(err)
	}
	for _, tenant := range tenants {
		t.Cleanup(func() { _, _ = db.Exec(`DELETE FROM pos_audit_log WHERE session_id = ?`, tenant.sessionID) })
	}
	return tillHTTP{db: db, mux: mux}
}

type storedEntry struct {
	ID     string  `json:"id"`
	Reason *string `json:"reason"`
	Note   *string `json:"note"`
}

// create sends fields as one entry of tenant's open session.
func (h tillHTTP) create(ctx context.Context, t *testing.T, tenant registerTenant, fields map[string]any) (int, storedEntry) {
	t.Helper()
	body := map[string]any{
		"branch_id":  fmt.Sprint(tenant.branchID),
		"session_id": fmt.Sprint(tenant.sessionID),
		"amount":     6,
	}
	for name, value := range fields {
		body[name] = value
	}
	raw, err := json.Marshal(body)
	if err != nil {
		t.Fatal(err)
	}
	req := httptest.NewRequest(http.MethodPost, "/pos/cash/v1/entries", strings.NewReader(string(raw)))
	req.Header.Set("Content-Type", "application/json")
	rec := httptest.NewRecorder()
	h.mux.ServeHTTP(rec, req.WithContext(ctx))
	var answer struct{ Entry storedEntry }
	if err := json.Unmarshal(rec.Body.Bytes(), &answer); err != nil {
		t.Fatalf("%v in %s", err, rec.Body)
	}
	return rec.Code, answer.Entry
}

// line is the entry's own History line.
func (h tillHTTP) line(t *testing.T, tenant registerTenant, entryID string) (reason, note string) {
	t.Helper()
	if err := h.db.QueryRow(`SELECT reason, note FROM pos_audit_log WHERE business_id = ? AND entity_id = ? AND action = ?`,
		tenant.businessID, entryID, poshistory.ActionRegisterEntryRecorded).Scan(&reason, &note); err != nil {
		t.Fatalf("history line of entry %s: %v", entryID, err)
	}
	return reason, note
}

func words(value *string) string {
	if value == nil {
		return "none"
	}
	return *value
}

func newEntryID() string { return fmt.Sprintf("reason-%d", time.Now().UnixNano()) }

// The reason the cashier picked and their note are stored on the entry and
// shown on its line. A retry with another note changes neither.
func TestEntryReasonAndNoteLandInHistory(t *testing.T) {
	a := seedRegisterTenant(t, testutil.OpenDB(t), testutil.OwnerID, "USD")
	till := newTillHTTP(t, a)
	ctx := registerCtx(a, "pos:register:use")
	entry := map[string]any{"client_entry_id": newEntryID(), "type": "cash_out", "reason": "small_purchase", "note": "  Lemons for the bar "}
	code, created := till.create(ctx, t, a, entry)
	if code != http.StatusOK || words(created.Reason) != "small_purchase" || words(created.Note) != "Lemons for the bar" {
		t.Fatalf("%d, reason %q, note %q", code, words(created.Reason), words(created.Note))
	}

	entry["note"] = "Something else"
	code, again := till.create(ctx, t, a, entry)
	if code != http.StatusOK || again.ID != created.ID || words(again.Note) != "Lemons for the bar" {
		t.Fatalf("retry: %d, entry %s, note %q", code, again.ID, words(again.Note))
	}
	if reason, note := till.line(t, a, created.ID); reason != "small_purchase" || note != "Lemons for the bar" {
		t.Fatalf("line: reason %q, note %q", reason, note)
	}
}

// Cash that has moved is never refused for its reason: an entry from an older
// till or queue carries none, Other may come with no note, and the owner may
// have taken a reason off the list since.
func TestAnEntryIsNeverRefusedForItsReason(t *testing.T) {
	a := seedRegisterTenant(t, testutil.OpenDB(t), testutil.OwnerID, "USD")
	till := newTillHTTP(t, a)
	ctx := registerCtx(a, "pos:register:use")
	for name, tc := range map[string]struct {
		sent         map[string]any
		reason, note string
	}{
		"an older till's cash in":     {map[string]any{"type": "cash_in"}, "none", "none"},
		"an older till's cash out":    {map[string]any{"type": "cash_out", "reason": "Milk"}, "Milk", "none"},
		"a drop":                      {map[string]any{"type": "drop", "note": "Evening drop"}, "none", "Evening drop"},
		"other with no note":          {map[string]any{"type": "cash_in", "reason": "other"}, "other", "none"},
		"other with a blank note":     {map[string]any{"type": "cash_in", "reason": "other", "note": "  "}, "other", "none"},
		"a reason taken off the list": {map[string]any{"type": "cash_out", "reason": "Bank run"}, "Bank run", "none"},
	} {
		t.Run(name, func(t *testing.T) {
			tc.sent["client_entry_id"] = newEntryID()
			code, entry := till.create(ctx, t, a, tc.sent)
			if code != http.StatusOK || words(entry.Reason) != tc.reason || words(entry.Note) != tc.note {
				t.Fatalf("%d, reason %q, note %q, want %q and %q", code, words(entry.Reason), words(entry.Note), tc.reason, tc.note)
			}
		})
	}
}

// The limits count characters, not bytes: a note of 1,000 Arabic letters is
// 2,000 bytes and is kept whole, on the entry and on its line.
func TestALongArabicNoteIsKeptWhole(t *testing.T) {
	a := seedRegisterTenant(t, testutil.OpenDB(t), testutil.OwnerID, "USD")
	till := newTillHTTP(t, a)
	long := string([]rune(strings.Repeat("ملاحظة طويلة ", 100))[:999]) + "ة"
	if utf8.RuneCountInString(long) != 1000 || len(long) <= 1000 {
		t.Fatalf("the note has %d characters and %d bytes", utf8.RuneCountInString(long), len(long))
	}
	code, entry := till.create(registerCtx(a, "pos:register:use"), t, a, map[string]any{
		"client_entry_id": newEntryID(), "type": "cash_out", "reason": "other", "note": long,
	})
	if code != http.StatusOK || words(entry.Note) != long {
		t.Fatalf("%d, the entry holds %d characters of the note", code, utf8.RuneCountInString(words(entry.Note)))
	}
	if _, note := till.line(t, a, entry.ID); note != long {
		t.Fatalf("the line holds %d characters of the note", utf8.RuneCountInString(note))
	}
}

// An entry may hold a longer reason than a History line can. The line keeps
// its start, and the entry keeps all of it.
func TestAnEntryWithALongReasonIsRecorded(t *testing.T) {
	a := seedRegisterTenant(t, testutil.OpenDB(t), testutil.OwnerID, "USD")
	till := newTillHTTP(t, a)
	long := strings.Repeat("é", 300)
	code, entry := till.create(registerCtx(a, "pos:register:use"), t, a, map[string]any{
		"client_entry_id": newEntryID(), "type": "cash_out", "reason": long,
	})
	if code != http.StatusOK || words(entry.Reason) != long {
		t.Fatalf("%d, the entry holds %d characters of the reason", code, utf8.RuneCountInString(words(entry.Reason)))
	}
	reason, _ := till.line(t, a, entry.ID)
	if utf8.RuneCountInString(reason) != maxHistoryReason || !strings.HasSuffix(reason, "é…") {
		t.Fatalf("the line has %d characters: %q", utf8.RuneCountInString(reason), reason)
	}
	exact := strings.Repeat("é", maxHistoryReason)
	if historyReason(&exact) != exact {
		t.Fatal("a reason that fits was cut")
	}
}

// A reason and note open nothing: the same people may record the entry as
// before, and one business never sees another's.
func TestWhoMayRecordAnEntryWithAReason(t *testing.T) {
	db := testutil.OpenDB(t)
	a := seedRegisterTenant(t, db, testutil.OwnerID, "USD")
	b := seedRegisterTenant(t, db, 991217, "USD")
	till := newTillHTTP(t, a, b)
	entryID := newEntryID()
	for _, tc := range []struct {
		name string
		ctx  context.Context
		want int
	}{
		{"a member without Use the Register", tillAccess(a, nil, "pos:cash:view", "pos:orders:create"), http.StatusForbidden},
		{"a member with Use the Register", tillAccess(a, nil, "pos:register:use"), http.StatusOK},
		{"an admin", tillAccess(a, asAdmin), http.StatusOK},
		{"the owner", tillAccess(a, asOwner), http.StatusOK},
	} {
		t.Run(tc.name, func(t *testing.T) {
			code, _ := till.create(tc.ctx, t, a, map[string]any{"client_entry_id": newEntryID(), "type": "cash_in", "reason": "change_for_till", "note": "For the week"})
			if code != tc.want {
				t.Fatalf("answered %d, want %d", code, tc.want)
			}
		})
	}

	_, ours := till.create(registerCtx(a, "pos:register:use"), t, a, map[string]any{"client_entry_id": entryID, "type": "cash_in", "reason": "other", "note": "Ours"})
	code, theirs := till.create(registerCtx(b, "pos:register:use"), t, b, map[string]any{"client_entry_id": entryID, "type": "cash_in", "reason": "other", "note": "Theirs"})
	if code != http.StatusOK || theirs.ID == ours.ID || words(theirs.Note) != "Theirs" {
		t.Fatalf("the other business got %d, entry %s, note %q", code, theirs.ID, words(theirs.Note))
	}
	if code, _ := till.create(tillAccess(b, asOwner), t, a, map[string]any{"client_entry_id": newEntryID(), "type": "cash_in"}); code == http.StatusOK {
		t.Fatal("another business's owner recorded an entry here")
	}
}
