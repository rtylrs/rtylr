package application

import (
	"context"
	"errors"
	"testing"
	"time"

	"github.com/voxire/onion/internal/modules/finance/journal/internal/domain"
)

// fakeFacts pages its facts the way the event reader does: dispatched since
// the time, after the event id, in id order.
type fakeFacts struct {
	facts []domain.DispatchedRegisterFact
	reads int
}

func (f *fakeFacts) DispatchedRegisterFacts(_ context.Context, since time.Time, after uint64, limit int32) ([]domain.DispatchedRegisterFact, error) {
	f.reads++
	var out []domain.DispatchedRegisterFact
	for _, fact := range f.facts {
		if fact.EventID > after && !fact.DispatchedAt.Before(since) && len(out) < int(limit) {
			out = append(out, fact)
		}
	}
	return out, nil
}

func dispatchedFacts(n int, business int64, start time.Time) []domain.DispatchedRegisterFact {
	out := make([]domain.DispatchedRegisterFact, n)
	for i := range out {
		out[i] = domain.DispatchedRegisterFact{
			EventID: uint64(i + 1), BusinessID: business, EntryID: int64(100 + i),
			DispatchedAt: start.Add(time.Duration(i) * time.Second),
		}
	}
	return out
}

func decodeAs(amount string) func(domain.DispatchedRegisterFact) (domain.RegisterPosting, error) {
	return func(f domain.DispatchedRegisterFact) (domain.RegisterPosting, error) {
		p := posting("drop", "drawer", "safe", amount)
		p.EntryID, p.BusinessID, p.Currency = f.EntryID, f.BusinessID, "KWD"
		return p, nil
	}
}

var replayStart = time.Date(2026, 12, 15, 6, 0, 0, 0, time.UTC)

func TestReplayPostsEveryHeldFactAcrossPages(t *testing.T) {
	s, repo, _ := newRegisterService()
	facts := &fakeFacts{facts: dispatchedFacts(450, 7, replayStart)}
	s.SetRegisterFactReader(facts)

	result, err := s.ReplayHeldRegisterFacts(context.Background(), replayStart, decodeAs("1.235"))
	if err != nil {
		t.Fatal(err)
	}
	if result.Posted != 450 || len(repo.posted) != 450 || result.Failed != 0 {
		t.Fatalf("posted %d (%d lines), failed %d; want 450", result.Posted, len(repo.posted), result.Failed)
	}
	if facts.reads != 3 {
		t.Fatalf("read %d pages, want 3", facts.reads)
	}
	if want := replayStart.Add(449 * time.Second); !result.Latest.Equal(want) {
		t.Fatalf("latest %v, want %v", result.Latest, want)
	}
	if repo.posted[449].src.ID != 549 || repo.posted[0].src.Amount != domain.Thousandths(1235) {
		t.Fatalf("posted %+v and %+v", repo.posted[0].src, repo.posted[449].src)
	}
}

func TestReplaySkipsEntriesTheirOwnBusinessAlreadyPosted(t *testing.T) {
	s, repo, _ := newRegisterService()
	// Business 7 posted entry 101; business 8's fact for entry 101 is its own.
	repo.postedEntries = map[int64]map[int64]bool{7: {101: true}}
	facts := dispatchedFacts(2, 7, replayStart)
	other := dispatchedFacts(2, 8, replayStart)
	other[0].EventID, other[1].EventID = 3, 4
	s.SetRegisterFactReader(&fakeFacts{facts: append(facts, other...)})

	result, err := s.ReplayHeldRegisterFacts(context.Background(), replayStart, decodeAs("1.235"))
	if err != nil || result.Posted != 3 {
		t.Fatalf("result %+v err %v, want 3 posted", result, err)
	}
	for _, p := range repo.posted {
		if p.src.BusinessID == 7 && p.src.ID == 101 {
			t.Fatal("business 7's posted entry was posted again")
		}
	}
}

func TestReplayReportsAFailedFactAndPostsTheRest(t *testing.T) {
	s, repo, _ := newRegisterService()
	s.SetRegisterFactReader(&fakeFacts{facts: dispatchedFacts(3, 7, replayStart)})

	result, err := s.ReplayHeldRegisterFacts(context.Background(), replayStart, func(f domain.DispatchedRegisterFact) (domain.RegisterPosting, error) {
		if f.EventID == 2 {
			return domain.RegisterPosting{}, errors.New("undecodable")
		}
		return decodeAs("5.000")(f)
	})
	if err == nil || result.Failed != 1 || result.Posted != 2 || len(repo.posted) != 2 {
		t.Fatalf("result %+v err %v, want 2 posted and 1 failed with an error", result, err)
	}
}

func TestReplayReadsOnlyItsWindow(t *testing.T) {
	s, _, _ := newRegisterService()
	s.SetRegisterFactReader(&fakeFacts{facts: dispatchedFacts(10, 7, replayStart)})

	result, err := s.ReplayHeldRegisterFacts(context.Background(), replayStart.Add(5*time.Second), decodeAs("5.000"))
	if err != nil || result.Posted != 5 {
		t.Fatalf("result %+v err %v, want the 5 facts inside the window", result, err)
	}
}

func TestReplayRefusesWithoutItsReader(t *testing.T) {
	s, _, _ := newRegisterService()
	if _, err := s.ReplayHeldRegisterFacts(context.Background(), replayStart, decodeAs("5.000")); !errors.Is(err, ErrRegisterFactsNotWired) {
		t.Fatalf("got %v, want ErrRegisterFactsNotWired", err)
	}
}

// Money from a customer never has a journal entry of its own, so it is not
// held: the replay reports only what it posted.
func TestReplayLeavesMoneyFromACustomerAlone(t *testing.T) {
	s, repo, _ := newRegisterService()
	s.SetRegisterFactReader(&fakeFacts{facts: dispatchedFacts(3, 7, replayStart)})
	types := map[uint64]string{1: "customer_payment", 2: "customer_deposit", 3: "drop"}

	result, err := s.ReplayHeldRegisterFacts(context.Background(), replayStart, func(f domain.DispatchedRegisterFact) (domain.RegisterPosting, error) {
		p, err := decodeAs("5.000")(f)
		p.Type = types[f.EventID]
		return p, err
	})
	if err != nil || result.Posted != 1 || len(repo.posted) != 1 || repo.posted[0].src.ID != 102 {
		t.Fatalf("result %+v err %v posted %+v, want the drop alone", result, err, repo.posted)
	}
}
