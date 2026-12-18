package application

import (
	"context"
	"encoding/json"
	"fmt"
	"strconv"
	"time"

	"github.com/voxire/onion/internal/modules/pos/audit/internal/domain"
	"github.com/voxire/onion/internal/platform/cache/cacher"
	cacheKeys "github.com/voxire/onion/internal/platform/cache/keys"
	"github.com/voxire/onion/internal/platform/cursor"
	"github.com/voxire/onion/internal/platform/logger"
	"github.com/voxire/onion/internal/platform/poshistory"
)

const (
	posAuditScope         = "pos_audit"
	posAuditTTL           = 30 * time.Second
	defaultPageSize int32 = 50
	maxPageSize     int32 = 100
)

type repository interface {
	List(ctx context.Context, filter domain.AuditLogFilter) ([]domain.AuditLog, error)
	Create(ctx context.Context, input domain.AuditLogInput) (int64, error)
	HistoryAfter(ctx context.Context, businessID int64, key string) (json.RawMessage, bool, error)
	HistoryLineID(ctx context.Context, businessID int64, key string) (int64, bool, error)
	PlacesInBusiness(ctx context.Context, businessID, locationID int64, terminalID *int64) (bool, error)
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

// PlacesInBusiness reports whether a location and an optional register belong
// to the business, so a reader never learns about another business's places.
func (s *Service) PlacesInBusiness(ctx context.Context, businessID, locationID int64, terminalID *int64) (bool, error) {
	return s.repo.PlacesInBusiness(ctx, businessID, locationID, terminalID)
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

	detail := fmt.Sprintf("list|from=%d|to=%d|b=%s|t=%s|e=%s|g=%s|a=%s|et=%s|limit=%d|cat=%s|cid=%s",
		filter.From.UnixNano(), filter.To.UnixNano(), int64OrEmpty(filter.BranchID), int64OrEmpty(filter.TerminalID),
		int64OrEmpty(filter.EmployeeID), strOrEmpty(filter.Group), strOrEmpty(filter.Action), strOrEmpty(filter.EntityType),
		filter.Limit, timeOrEmpty(filter.CursorCreatedAt), int64OrEmpty(filter.CursorID))
	key := cacheKeys.Scoped(posAuditScope, filter.BusinessID, detail)
	return cacher.Of[domain.AuditLogPage]().GetOrComputeSingle(ctx, key+"|domain=v3",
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
		CorrectsID:  s.correctedLine(ctx, event),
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

// correctedLine is the id of the line an event corrects, or nil. An event is
// worth more than its link, so a line that cannot be read costs the link only.
func (s *Service) correctedLine(ctx context.Context, event poshistory.Event) *int64 {
	if event.CorrectsID != nil || event.CorrectsKey == "" {
		return event.CorrectsID
	}
	id, found, err := s.repo.HistoryLineID(ctx, event.BusinessID, event.CorrectsKey)
	if err != nil {
		logger.Ctx(ctx).Warn("history line to correct not read", logger.Error(err),
			logger.Any("business_id", event.BusinessID), logger.String("key", event.CorrectsKey))
	}
	if !found {
		return nil
	}
	return &id
}

func strOrEmpty(p *string) string {
	if p == nil {
		return ""
	}
	return *p
}

func int64OrEmpty(p *int64) string {
	if p == nil {
		return ""
	}
	return strconv.FormatInt(*p, 10)
}

func timeOrEmpty(p *time.Time) string {
	if p == nil {
		return ""
	}
	return strconv.FormatInt(p.UnixNano(), 10)
}
