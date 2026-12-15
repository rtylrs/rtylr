package application

import (
	"context"
	"errors"
	"fmt"
	"time"

	"github.com/voxire/onion/internal/modules/finance/journal/internal/domain"
)

// replayPageSize bounds each read of dispatched facts.
const replayPageSize = 200

// ErrRegisterFactsNotWired means the module was built without the event
// reader the replay reads facts from.
var ErrRegisterFactsNotWired = errors.New("register fact reader is not wired")

// RegisterFactReader pages the Register facts the dispatcher marked
// dispatched since a time, after an event id, in id order.
type RegisterFactReader interface {
	DispatchedRegisterFacts(ctx context.Context, since time.Time, afterEventID uint64, limit int32) ([]domain.DispatchedRegisterFact, error)
}

// SetRegisterFactReader supplies the facts ReplayHeldRegisterFacts reads.
func (s *Service) SetRegisterFactReader(reader RegisterFactReader) {
	s.registerFacts = reader
}

// ReplayResult says what a replay did. Latest is the newest dispatch time it
// read.
type ReplayResult struct {
	Posted int
	Failed int
	Latest time.Time
}

// ReplayHeldRegisterFacts posts the Register facts dispatched since the given
// time that have no journal entry, checking each business's own entries.
// decode turns a fact into its posting. A fact that fails is reported and
// left for the next run; posting is idempotent per entry, so a fact posted
// meanwhile is not posted twice.
func (s *Service) ReplayHeldRegisterFacts(ctx context.Context, since time.Time, decode func(domain.DispatchedRegisterFact) (domain.RegisterPosting, error)) (ReplayResult, error) {
	var result ReplayResult
	if s.registerFacts == nil {
		return result, ErrRegisterFactsNotWired
	}
	var (
		failures []error
		after    uint64
	)
	for {
		facts, err := s.registerFacts.DispatchedRegisterFacts(ctx, since, after, replayPageSize)
		if err != nil {
			return result, errors.Join(append(failures, fmt.Errorf("list dispatched register facts: %w", err))...)
		}
		held, err := s.heldAmong(ctx, facts)
		if err != nil {
			return result, errors.Join(append(failures, err)...)
		}
		for _, fact := range facts {
			after = fact.EventID
			if fact.DispatchedAt.After(result.Latest) {
				result.Latest = fact.DispatchedAt
			}
			if !held[fact.EventID] {
				continue
			}
			posting, err := decode(fact)
			if err == nil && moneyFromCustomer(posting) {
				continue
			}
			if err == nil {
				err = s.PostRegisterEntry(ctx, posting)
			}
			if err != nil {
				result.Failed++
				failures = append(failures, fmt.Errorf("register fact %d of business %d: %w", fact.EventID, fact.BusinessID, err))
				continue
			}
			result.Posted++
		}
		if len(facts) < replayPageSize {
			return result, errors.Join(failures...)
		}
	}
}

// heldAmong returns the facts, by event id, whose entry is not in their own
// business's journal.
func (s *Service) heldAmong(ctx context.Context, facts []domain.DispatchedRegisterFact) (map[uint64]bool, error) {
	byBusiness := map[int64][]int64{}
	for _, f := range facts {
		byBusiness[f.BusinessID] = append(byBusiness[f.BusinessID], f.EntryID)
	}
	posted := make(map[int64]map[int64]bool, len(byBusiness))
	for business, entries := range byBusiness {
		p, err := s.repo.PostedRegisterEntries(ctx, business, entries)
		if err != nil {
			return nil, fmt.Errorf("read posted register entries of business %d: %w", business, err)
		}
		posted[business] = p
	}
	held := make(map[uint64]bool, len(facts))
	for _, f := range facts {
		if !posted[f.BusinessID][f.EntryID] {
			held[f.EventID] = true
		}
	}
	return held, nil
}
