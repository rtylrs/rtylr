package journal

import (
	"context"
	"sync"
	"time"

	poscontract "github.com/voxire/onion/internal/contracts/pos"
	"github.com/voxire/onion/internal/modules/finance/journal/internal/domain"
	"github.com/voxire/onion/internal/platform/eventbus"
	platformjobs "github.com/voxire/onion/internal/platform/jobs"
	"github.com/voxire/onion/internal/platform/logger"
)

// ReplayHeldRegisterFactsJob posts Register facts that a previous release
// acknowledged without a journal entry. #1883's journal held amounts with a
// third decimal place; a release migrates the database before it replaces the
// worker, so the replay runs from the new worker, never from the migration,
// and it keeps running to catch any fact the old worker holds while both run.
const ReplayHeldRegisterFactsJob = "finance.journal.replay_held_register_facts"

const replayHeldSchedule = "*/10 * * * *"

// registerHoldsBegan is the earliest a fact can have been held: #1883, the
// only code that held, could not run before it.
var registerHoldsBegan = time.Date(2026, 12, 15, 0, 0, 0, 0, time.UTC)

// replayOverlap re-reads the end of the previous window, for facts whose
// dispatch committed while the previous run was reading.
const replayOverlap = 15 * time.Minute

// heldReplay remembers how far the job has read, so after its first full
// pass a run reads only facts dispatched since the previous one.
type heldReplay struct {
	mu    sync.Mutex
	since time.Time
}

// RegisterJobs registers the held Register fact replay with the worker.
func (m *Module) RegisterJobs(_ context.Context, registry *platformjobs.Registry) {
	_ = registry.Register(platformjobs.Job{
		Name:        ReplayHeldRegisterFactsJob,
		Description: "Post Register facts acknowledged without a journal entry",
		Schedule:    platformjobs.ScheduleFromEnv("JOURNAL_REPLAY_HELD_SCHEDULE", replayHeldSchedule),
		Handler:     m.ReplayHeldRegisterFacts,
	})
}

// ReplayHeldRegisterFacts posts every held Register fact in the job's window.
func (m *Module) ReplayHeldRegisterFacts(ctx context.Context) error {
	m.replay.mu.Lock()
	defer m.replay.mu.Unlock()
	since := m.replay.since
	if since.IsZero() {
		since = registerHoldsBegan
	}
	started := time.Now()
	result, err := m.service.ReplayHeldRegisterFacts(ctx, since, func(fact domain.DispatchedRegisterFact) (domain.RegisterPosting, error) {
		return registerPosting(fact.EventID, fact.BusinessID, fact.EntryID, fact.Payload)
	})
	if result.Posted > 0 || result.Failed > 0 {
		logger.Ctx(ctx).Info("replayed held register facts",
			logger.Any("posted", result.Posted),
			logger.Any("failed", result.Failed),
		)
	}
	if err != nil {
		// The window stays, so the failed facts are read again next run.
		return err
	}
	m.replay.since = started.Add(-replayOverlap)
	return nil
}

// registerFacts reads Register facts from the event bus for the replay.
type registerFacts struct{ events *eventbus.SQLReader }

func (r registerFacts) DispatchedRegisterFacts(ctx context.Context, since time.Time, afterEventID uint64, limit int32) ([]domain.DispatchedRegisterFact, error) {
	events, err := r.events.ListDispatched(ctx, poscontract.RegisterEntryRecordedType, since, afterEventID, limit)
	if err != nil {
		return nil, err
	}
	out := make([]domain.DispatchedRegisterFact, 0, len(events))
	for _, e := range events {
		if e.SubjectType != poscontract.RegisterEntrySubjectType || e.BusinessID <= 0 || e.SubjectID <= 0 {
			continue
		}
		payload, _ := e.Payload.([]byte)
		out = append(out, domain.DispatchedRegisterFact{
			EventID:      e.ID,
			BusinessID:   e.BusinessID,
			EntryID:      e.SubjectID,
			Payload:      payload,
			DispatchedAt: e.DispatchedAt,
		})
	}
	return out, nil
}
