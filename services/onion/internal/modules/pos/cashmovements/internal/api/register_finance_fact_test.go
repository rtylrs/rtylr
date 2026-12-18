package api

import (
	"context"
	"database/sql"
	"encoding/json"
	"errors"
	"fmt"
	"net/http"
	"testing"
	"time"

	poscontract "github.com/voxire/onion/internal/contracts/pos"
	"github.com/voxire/onion/internal/modules/pos/cashmovements/internal/application"
	"github.com/voxire/onion/internal/modules/pos/cashmovements/internal/infrastructure"
	"github.com/voxire/onion/internal/testutil"
)

type financeFact struct {
	subjectID int64
	entry     poscontract.RecordedRegisterEntry
}

// financeFacts reads the Register facts business published for these
// entries, and removes them when the test ends.
func financeFacts(t *testing.T, db *sql.DB, businessID int64, entryIDs ...int64) []financeFact {
	t.Helper()
	var facts []financeFact
	for _, id := range entryIDs {
		t.Cleanup(func() {
			_, _ = db.Exec(`DELETE FROM pos_outbox WHERE business_id = ? AND subject_type = ? AND subject_id = ?`, businessID, poscontract.RegisterEntrySubjectType, id)
		})
		rows, err := db.Query(`SELECT subject_id, payload FROM pos_outbox WHERE business_id = ? AND event_type = ? AND subject_type = ? AND subject_id = ?`,
			businessID, poscontract.RegisterEntryRecordedType, poscontract.RegisterEntrySubjectType, id)
		if err != nil {
			t.Fatal(err)
		}
		for rows.Next() {
			var f financeFact
			var payload []byte
			if err := rows.Scan(&f.subjectID, &payload); err != nil {
				t.Fatal(err)
			}
			if err := json.Unmarshal(payload, &f.entry); err != nil {
				t.Fatalf("decode fact: %v", err)
			}
			facts = append(facts, f)
		}
		if err := rows.Err(); err != nil {
			t.Fatal(err)
		}
		_ = rows.Close()
	}
	return facts
}

// postingFor posts the Register entries of the given businesses, whose
// reporting time zone is Beirut.
func postingFor(businesses ...int64) application.FinancePosting {
	return application.FinancePosting{
		Enabled: func(_ context.Context, businessID int64) (bool, error) {
			for _, b := range businesses {
				if b == businessID {
					return true, nil
				}
			}
			return false, nil
		},
		Timezone: func(context.Context, int64) (string, error) { return "Asia/Beirut", nil },
	}
}

func TestARegisterEntryPublishesItsFinanceFactWithTheEntryOnce(t *testing.T) {
	db := testutil.OpenDB(t)
	a := seedRegisterTenant(t, db, testutil.OwnerID, "USD")
	service := application.NewService(context.Background(), infrastructure.NewRepository(db), usdBase)
	service.SetFinancePosting(postingFor(a.businessID))
	cashAPI := NewCashAPI(service)
	cashAPI.History = &memoryHistory{}
	ctx := registerCtx(a, "pos:register:use")
	clientEntryID := fmt.Sprintf("fact-%d", time.Now().UnixNano())

	first, err := cashAPI.CreateRegisterEntry(ctx, entryRequest(a, clientEntryID, "drop", 40.25))
	if err != nil {
		t.Fatalf("create: %v", err)
	}
	if _, err := cashAPI.CreateRegisterEntry(ctx, entryRequest(a, clientEntryID, "drop", 40.25)); err != nil {
		t.Fatalf("retry: %v", err)
	}
	entryID := first.GetEntry().GetId()
	facts := financeFacts(t, db, a.businessID, entryID)
	if len(facts) != 1 {
		t.Fatalf("published %d facts for one entry and its retry, want 1", len(facts))
	}
	got := facts[0].entry
	if got.LocationID != a.branchID || got.SessionID != a.sessionID || got.Type != "drop" || got.From != "drawer" || got.To != "safe" ||
		got.Amount != "40.250" || got.Currency != "USD" || got.OccurredOn == "" || got.LocationName == "" {
		t.Fatalf("fact %+v does not describe the drop", got)
	}
}

func TestATopUpFromTheSafeTellsFinanceWhereTheCashCameFrom(t *testing.T) {
	db := testutil.OpenDB(t)
	a := seedRegisterTenant(t, db, testutil.OwnerID, "USD")
	service := application.NewService(context.Background(), infrastructure.NewRepository(db), usdBase)
	service.SetFinancePosting(postingFor(a.businessID))
	cashAPI := NewCashAPI(service)
	cashAPI.History = &memoryHistory{}
	req := entryRequest(a, fmt.Sprintf("topup-%d", time.Now().UnixNano()), "cash_in", 20)
	source := "safe"
	req.Source = &source

	res, err := cashAPI.CreateRegisterEntry(registerCtx(a, "pos:register:use"), req)
	if err != nil {
		t.Fatalf("create: %v", err)
	}
	facts := financeFacts(t, db, a.businessID, res.GetEntry().GetId())
	if len(facts) != 1 || facts[0].entry.From != "safe" || facts[0].entry.To != "drawer" {
		t.Fatalf("facts %+v, want one from the safe to the drawer", facts)
	}
}

// The fact says why in words, so the journal never shows a reason's code.
func TestTheFactSaysWhyTheCashMovedInWords(t *testing.T) {
	db := testutil.OpenDB(t)
	a := seedRegisterTenant(t, db, testutil.OwnerID, "USD")
	service := application.NewService(context.Background(), infrastructure.NewRepository(db), usdBase)
	service.SetFinancePosting(postingFor(a.businessID))
	cashAPI := NewCashAPI(service)
	cashAPI.History = &memoryHistory{}
	req := entryRequest(a, fmt.Sprintf("words-%d", time.Now().UnixNano()), "cash_out", 6)
	reason, note := "small_purchase", "Lemons"
	req.Reason, req.Note = &reason, &note

	res, err := cashAPI.CreateRegisterEntry(registerCtx(a, "pos:register:use"), req)
	if err != nil {
		t.Fatalf("create: %v", err)
	}
	facts := financeFacts(t, db, a.businessID, res.GetEntry().GetId())
	if len(facts) != 1 || facts[0].entry.Description != "Small purchase · Lemons" {
		t.Fatalf("facts %+v, want one that says Small purchase · Lemons", facts)
	}
}

func TestOnlyABusinessThatPostsRegisterEntriesPublishesFacts(t *testing.T) {
	db := testutil.OpenDB(t)
	a := seedRegisterTenant(t, db, testutil.OwnerID, "USD")
	b := seedRegisterTenant(t, db, 991214, "USD")
	service := application.NewService(context.Background(), infrastructure.NewRepository(db), usdBase)
	service.SetFinancePosting(postingFor(a.businessID))
	cashAPI := NewCashAPI(service)
	cashAPI.History = &memoryHistory{}
	clientEntryID := fmt.Sprintf("tenant-%d", time.Now().UnixNano())

	resA, err := cashAPI.CreateRegisterEntry(registerCtx(a, "pos:register:use"), entryRequest(a, clientEntryID, "drop", 5))
	if err != nil {
		t.Fatal(err)
	}
	resB, err := cashAPI.CreateRegisterEntry(registerCtx(b, "pos:register:use"), entryRequest(b, clientEntryID, "drop", 7))
	if err != nil {
		t.Fatal(err)
	}
	if facts := financeFacts(t, db, a.businessID, resA.GetEntry().GetId()); len(facts) != 1 {
		t.Fatalf("business A published %d facts, want 1", len(facts))
	}
	if facts := financeFacts(t, db, b.businessID, resB.GetEntry().GetId()); len(facts) != 0 {
		t.Fatalf("business B, which does not post, published %+v", facts)
	}
	// Nothing for B's entry was filed under A either.
	if facts := financeFacts(t, db, a.businessID, resB.GetEntry().GetId()); len(facts) != 0 {
		t.Fatalf("business B's entry was published under business A: %+v", facts)
	}

	// An entry refused for naming another business's session publishes nothing.
	foreign := entryRequest(a, clientEntryID+"-foreign", "drop", 1)
	foreign.SessionId = &b.sessionID
	if _, err := cashAPI.CreateRegisterEntry(registerCtx(a, "pos:register:use"), foreign); cashStatus(err) != http.StatusNotFound {
		t.Fatalf("foreign session: got %v", err)
	}
	var n int
	if err := db.QueryRow(`SELECT COUNT(*) FROM pos_outbox WHERE event_type = ? AND JSON_EXTRACT(payload, '$.session_id') = ?`,
		poscontract.RegisterEntryRecordedType, b.sessionID).Scan(&n); err != nil {
		t.Fatal(err)
	}
	if n != 0 {
		t.Fatalf("%d facts name business B's session", n)
	}
}

func TestAnEntryJustAfterLocalMidnightPostsOnTheLocalDay(t *testing.T) {
	db := testutil.OpenDB(t)
	a := seedRegisterTenant(t, db, testutil.OwnerID, "USD")
	service := application.NewService(context.Background(), infrastructure.NewRepository(db), usdBase)
	service.SetFinancePosting(postingFor(a.businessID))
	cashAPI := NewCashAPI(service)
	cashAPI.History = &memoryHistory{}
	// 22:30 UTC on 14 December is 00:30 on 15 December in Beirut.
	req := entryRequest(a, fmt.Sprintf("midnight-%d", time.Now().UnixNano()), "drop", 3)
	madeAt := "2026-12-14T22:30:00Z"
	req.OccurredAt = &madeAt

	res, err := cashAPI.CreateRegisterEntry(registerCtx(a, "pos:register:use"), req)
	if err != nil {
		t.Fatalf("create: %v", err)
	}
	facts := financeFacts(t, db, a.businessID, res.GetEntry().GetId())
	if len(facts) != 1 || facts[0].entry.OccurredOn != "2026-12-15" {
		t.Fatalf("facts %+v, want one dated 2026-12-15", facts)
	}
}

func TestAFailedPostingLookupRefusesTheEntryForTheTillToRetry(t *testing.T) {
	db := testutil.OpenDB(t)
	a := seedRegisterTenant(t, db, testutil.OwnerID, "USD")
	lookupDown := errors.New("feature store unavailable")
	for name, posting := range map[string]application.FinancePosting{
		"flag": {Enabled: func(context.Context, int64) (bool, error) { return false, lookupDown }},
		"time zone": {
			Enabled:  func(context.Context, int64) (bool, error) { return true, nil },
			Timezone: func(context.Context, int64) (string, error) { return "", lookupDown },
		},
	} {
		t.Run(name, func(t *testing.T) {
			service := application.NewService(context.Background(), infrastructure.NewRepository(db), usdBase)
			service.SetFinancePosting(posting)
			cashAPI := NewCashAPI(service)
			cashAPI.History = &memoryHistory{}
			clientEntryID := fmt.Sprintf("lookup-%d", time.Now().UnixNano())

			_, err := cashAPI.CreateRegisterEntry(registerCtx(a, "pos:register:use"), entryRequest(a, clientEntryID, "drop", 2))
			if status := cashStatus(err); status < 500 {
				t.Fatalf("got %v (status %d), want a server error the till retries", err, status)
			}
			if n := countEntries(t, db, a.businessID, clientEntryID); n != 0 {
				t.Fatalf("stored %d entries without their posting", n)
			}
		})
	}
}

func TestBothLegsOfASwapPublishTheirFacts(t *testing.T) {
	cashAPI, _ := currencyAPI(t, lebanonAndKuwait())
	db := testutil.OpenDB(t)
	a := seedRegisterTenant(t, db, testutil.OwnerID, "USD")
	cashAPI.Service.SetFinancePosting(postingFor(a.businessID))

	res, err := cashAPI.CreateCurrencySwap(registerCtx(a, "pos:register:use"), swapRequest(a, "USD", 10, "LBP", 895000))
	if err != nil {
		t.Fatalf("swap: %v", err)
	}
	out, in := res.GetSwap().GetOutLeg(), res.GetSwap().GetInLeg()
	facts := financeFacts(t, db, a.businessID, out.GetId(), in.GetId())
	if len(facts) != 2 {
		t.Fatalf("published %d facts for a swap, want one per leg", len(facts))
	}
	if facts[0].entry.Type != "swap_out" || facts[0].entry.Currency != "USD" || facts[0].entry.To != "exchange" ||
		facts[1].entry.Type != "swap_in" || facts[1].entry.Currency != "LBP" || facts[1].entry.From != "exchange" {
		t.Fatalf("swap facts %+v", facts)
	}
}
