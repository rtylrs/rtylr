package journal

import (
	"context"
	"encoding/json"
	"fmt"
	"testing"
	"time"

	poscontract "github.com/voxire/onion/internal/contracts/pos"
	"github.com/voxire/onion/internal/modules/finance/accounts"
	"github.com/voxire/onion/internal/platform/eventbus"
	"github.com/voxire/onion/internal/testutil"
)

type postedRegisterLine struct {
	code          string
	debit, credit string
}

func TestRegisterFactsPostOncePerEntryIntoEachBusinessesOwnAccounts(t *testing.T) {
	db := testutil.OpenDB(t)
	ctx := context.Background()
	accountsModule := accounts.NewModule(ctx, db)
	m := NewModule(ctx, db)
	m.SetLedgerAccountProvider(accountsModule.LedgerAccountProvider())
	m.SetRegisterAccountProvider(accountsModule.RegisterAccountProvider())

	base := time.Now().UnixNano() % 1_000_000_000
	businessA, businessB := int64(992_000_000)+base%1000, int64(993_000_000)+base%1000
	locationA, locationB := base, base+1
	entryA, entryB := base, base+1
	t.Cleanup(func() {
		for _, business := range []int64{businessA, businessB} {
			_, _ = db.Exec(`DELETE l FROM finance_journal_lines l JOIN finance_journal_entries e ON e.id = l.entry_id WHERE e.business_id = ?`, business)
			_, _ = db.Exec(`DELETE FROM finance_journal_entries WHERE business_id = ?`, business)
			_, _ = db.Exec(`DELETE FROM finance_accounts WHERE business_id = ?`, business)
		}
	})

	fact := func(business, location, entry int64, amount string) eventbus.Event {
		payload, err := json.Marshal(poscontract.RecordedRegisterEntry{
			LocationID: location, LocationName: fmt.Sprintf("Cafe %d", location), Type: "drop",
			From: "drawer", To: "safe", Amount: amount, Currency: "USD", OccurredOn: "2026-12-15",
		})
		if err != nil {
			t.Fatal(err)
		}
		return eventbus.Event{
			BusinessID:  business,
			Type:        poscontract.RegisterEntryRecordedType,
			SubjectType: poscontract.RegisterEntrySubjectType,
			SubjectID:   entry,
			Payload:     payload,
		}
	}
	for _, event := range []eventbus.Event{
		fact(businessA, locationA, entryA, "40.250"),
		fact(businessA, locationA, entryA, "40.250"), // delivered again
		fact(businessB, locationB, entryB, "7.000"),
	} {
		if err := m.DispatchEvent(ctx, event); err != nil {
			t.Fatalf("dispatch: %v", err)
		}
	}

	lines := func(business, entry int64) []postedRegisterLine {
		t.Helper()
		rows, err := db.Query(`
			SELECT a.code, l.debit, l.credit
			FROM finance_journal_entries e
			JOIN finance_journal_lines l ON l.entry_id = e.id
			JOIN finance_accounts a ON a.id = l.account_id
			WHERE e.business_id = ? AND e.source_type = 'pos_register_entry' AND e.source_id = ? AND e.status = 'posted'
			  AND a.business_id = e.business_id
			ORDER BY l.debit DESC`, business, entry)
		if err != nil {
			t.Fatal(err)
		}
		defer func() { _ = rows.Close() }()
		var out []postedRegisterLine
		for rows.Next() {
			var line postedRegisterLine
			if err := rows.Scan(&line.code, &line.debit, &line.credit); err != nil {
				t.Fatal(err)
			}
			out = append(out, line)
		}
		if err := rows.Err(); err != nil {
			t.Fatal(err)
		}
		return out
	}

	gotA := lines(businessA, entryA)
	wantA := []postedRegisterLine{
		{code: fmt.Sprintf("1060-%d", locationA), debit: "40.250", credit: "0.000"},
		{code: fmt.Sprintf("1050-%d", locationA), debit: "0.000", credit: "40.250"},
	}
	if fmt.Sprint(gotA) != fmt.Sprint(wantA) {
		t.Fatalf("business A posted %v, want %v (one entry, even when delivered twice)", gotA, wantA)
	}
	gotB := lines(businessB, entryB)
	if len(gotB) != 2 || gotB[0].code != fmt.Sprintf("1060-%d", locationB) || gotB[0].debit != "7.000" {
		t.Fatalf("business B posted %v", gotB)
	}
	// B's entry id is not posted under A, and A's accounts were not used by B.
	if crossed := lines(businessA, entryB); len(crossed) != 0 {
		t.Fatalf("business B's entry posted under business A: %v", crossed)
	}
	var foreign int
	if err := db.QueryRow(`
		SELECT COUNT(*) FROM finance_journal_lines l
		JOIN finance_journal_entries e ON e.id = l.entry_id
		JOIN finance_accounts a ON a.id = l.account_id
		WHERE e.business_id IN (?, ?) AND a.business_id <> e.business_id`, businessA, businessB).Scan(&foreign); err != nil {
		t.Fatal(err)
	}
	if foreign != 0 {
		t.Fatalf("%d journal lines use another business's account", foreign)
	}
}
