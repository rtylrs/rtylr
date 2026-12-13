package application

import (
	"context"
	"encoding/json"
	"fmt"
	"time"

	"github.com/voxire/onion/internal/modules/pos/audit/internal/domain"
	"github.com/voxire/onion/internal/platform/cache/cacher"
	cacheKeys "github.com/voxire/onion/internal/platform/cache/keys"
	"github.com/voxire/onion/internal/platform/cursor"
	"github.com/voxire/onion/internal/platform/poshistory"
)

const (
	posAuditScope         = "pos_audit"
	posAuditTTL           = 30 * time.Second
	defaultPageSize int32 = 100
	maxPageSize     int32 = 100
)

type repository interface {
	List(ctx context.Context, filter domain.AuditLogFilter) ([]domain.AuditLog, error)
	Create(ctx context.Context, input domain.AuditLogInput) (int64, error)
	HistoryAfter(ctx context.Context, businessID int64, key string) (json.RawMessage, bool, error)
}

type Service struct {
	repo repository
}

func NewService(_ context.Context, repo repository) *Service {
	return &Service{repo: repo}
}

func invalidatePosAuditScope(ctx context.Context, businessID int64) {
	cacher.InvalidateScope(ctx, cacheKeys.ScopedPrefix(posAuditScope, businessID))
}

func (s *Service) List(ctx context.Context, filter domain.AuditLogFilter) ([]domain.AuditLog, error) {
	page, err := s.ListPage(ctx, filter)
	return page.Logs, err
}

func (s *Service) ListPage(ctx context.Context, filter domain.AuditLogFilter) (domain.AuditLogPage, error) {
	if filter.Limit <= 0 {
		filter.Limit = defaultPageSize
	}
	if filter.Limit > maxPageSize {
		filter.Limit = maxPageSize
	}
	pageSize := filter.Limit

	detail := fmt.Sprintf("list|a=%v|e=%v|et=%v|s=%v|end=%v|limit=%d|cursor=%v",
		strOrEmpty(filter.Action), filter.EmployeeID, strOrEmpty(filter.EntityType), strOrEmpty(filter.StartDate), strOrEmpty(filter.EndDate), filter.Limit, filter.CursorID)
	key := cacheKeys.Scoped(posAuditScope, filter.BusinessID, detail)
	return cacher.Of[domain.AuditLogPage]().GetOrComputeSingle(ctx, key+"|domain=v2",
		func(ctx context.Context) (domain.AuditLogPage, error) {
			filter.Limit = pageSize + 1
			logs, err := s.repo.List(ctx, filter)
			if err != nil {
				return domain.AuditLogPage{}, err
			}

			page := domain.AuditLogPage{Logs: logs}
			if int32(len(logs)) > pageSize { // #nosec G115 -- Reviewed width conversion uses validated application limits and the established database or contract field width.
				last := logs[pageSize-1]
				page.Logs = logs[:pageSize]
				page.NextCursor = cursor.EncodeCreatedAtID(cursor.CreatedAtID{CreatedAt: last.CreatedAt, ID: last.ID})
			}

			return page, nil
		},
		cacher.WithExpiry(ctx, posAuditTTL),
	)
}

// After returns the after state of the business's History line with this
// key, and whether the line exists.
func (s *Service) After(ctx context.Context, businessID int64, key string) (json.RawMessage, bool, error) {
	return s.repo.HistoryAfter(ctx, businessID, key)
}

// Record appends one line to the POS History. A retry of the same event
// (same business and key) leaves the History unchanged.
func (s *Service) Record(ctx context.Context, event poshistory.Event) error {
	if err := event.Validate(); err != nil {
		return err
	}
	before, err := poshistory.State(event.Before)
	if err != nil {
		return fmt.Errorf("encode history before state: %w", err)
	}
	after, err := poshistory.State(event.After)
	if err != nil {
		return fmt.Errorf("encode history after state: %w", err)
	}
	key := event.Key
	input := domain.AuditLogInput{
		BusinessID:  event.BusinessID,
		BranchID:    event.BranchID,
		TerminalID:  event.TerminalID,
		SessionID:   event.SessionID,
		EmployeeID:  event.EmployeeID,
		PosUserID:   event.PosUserID,
		Action:      event.Action,
		EntityType:  event.EntityType,
		EntityID:    event.EntityID,
		Reason:      event.Reason,
		Note:        event.Note,
		BeforeState: before,
		AfterState:  after,
		CorrectsID:  event.CorrectsID,
		HistoryKey:  &key,
	}
	if event.RecordedByUserID > 0 {
		recorder := event.RecordedByUserID
		input.RecordedByUserID = &recorder
	}
	if _, err := s.repo.Create(ctx, input); err != nil {
		return err
	}
	invalidatePosAuditScope(ctx, event.BusinessID)
	return nil
}

func strOrEmpty(p *string) string {
	if p == nil {
		return ""
	}
	return *p
}
