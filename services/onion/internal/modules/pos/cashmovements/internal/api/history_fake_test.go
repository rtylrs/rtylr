package api

import (
	"context"
	"encoding/json"
	"sync"

	"github.com/voxire/onion/internal/platform/poshistory"
)

// memoryHistory is a POS History that keeps lines in memory, one per
// business and key like the real one. fail makes every write fail; failOn
// fails only the writes it returns an error for.
type memoryHistory struct {
	mu     sync.Mutex
	lines  []poshistory.Event
	fail   error
	failOn func(poshistory.Event) error
}

func (h *memoryHistory) After(_ context.Context, businessID int64, key string) (json.RawMessage, bool, error) {
	h.mu.Lock()
	defer h.mu.Unlock()
	for _, line := range h.lines {
		if line.BusinessID == businessID && line.Key == key {
			after, err := poshistory.State(line.After)
			return after, true, err
		}
	}
	return nil, false, nil
}

func (h *memoryHistory) Record(_ context.Context, event poshistory.Event) error {
	if err := event.Validate(); err != nil {
		return err
	}
	h.mu.Lock()
	defer h.mu.Unlock()
	if h.fail != nil {
		return h.fail
	}
	if h.failOn != nil {
		if err := h.failOn(event); err != nil {
			return err
		}
	}
	for _, line := range h.lines {
		if line.BusinessID == event.BusinessID && line.Key == event.Key {
			return nil
		}
	}
	h.lines = append(h.lines, event)
	return nil
}

// forEntity returns the lines about one entry, oldest first.
func (h *memoryHistory) forEntity(businessID, entryID int64) []poshistory.Event {
	h.mu.Lock()
	defer h.mu.Unlock()
	var out []poshistory.Event
	for _, line := range h.lines {
		if line.BusinessID == businessID && line.EntityID != nil && *line.EntityID == entryID {
			out = append(out, line)
		}
	}
	return out
}
