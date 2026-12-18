package api

import (
	"context"
	"encoding/json"
	"sync"

	"github.com/voxire/onion/internal/platform/poshistory"
)

// memoryHistory keeps History lines in memory. Like the real History, a line
// lands once per business and key.
type memoryHistory struct {
	mu    sync.Mutex
	lines []poshistory.Event
}

func (h *memoryHistory) Record(_ context.Context, event poshistory.Event) error {
	if err := event.Validate(); err != nil {
		return err
	}
	h.mu.Lock()
	defer h.mu.Unlock()
	for _, line := range h.lines {
		if line.BusinessID == event.BusinessID && line.Key == event.Key {
			return nil
		}
	}
	h.lines = append(h.lines, event)
	return nil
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

func (h *memoryHistory) byAction(action string) []poshistory.Event {
	h.mu.Lock()
	defer h.mu.Unlock()
	var out []poshistory.Event
	for _, line := range h.lines {
		if line.Action == action {
			out = append(out, line)
		}
	}
	return out
}
