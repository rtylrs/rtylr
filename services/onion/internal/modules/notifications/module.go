package notifications

import (
	"context"
	"database/sql"
	"fmt"
	"net/http"
	"time"

	moduleinfra "github.com/voxire/onion/internal/modules/notifications/internal/infrastructure"

	"github.com/voxire/onion/internal/modules/notifications/internal/api"
	"github.com/voxire/onion/internal/modules/notifications/internal/application"
	"github.com/voxire/onion/internal/modules/notifications/internal/domain"
	hubnotificationv1 "github.com/voxire/voxie/gen/go/hub/notification/v1"
)

type Module struct {
	service *application.Service
}

type NotificationInput struct {
	OwnerID    int64
	BusinessID int64
	UserID     int64
	Title      string
	Body       string
	Type       string
	Link       string
}

func NewModule(ctx context.Context, db *sql.DB) *Module {
	return &Module{
		service: application.NewService(ctx, moduleinfra.NewRepository(db)),
	}
}

func (m *Module) CreateNotification(ctx context.Context, input NotificationInput) error {
	return m.service.Create(ctx, domain.Notification{
		OwnerID:    input.OwnerID,
		BusinessID: input.BusinessID,
		UserID:     input.UserID,
		Title:      input.Title,
		Body:       input.Body,
		Type:       input.Type,
		Link:       input.Link,
	})
}

// Event is something an app wants people to hear about. The app names the
// candidate recipients; Notify drops the actor and anyone no longer active in
// the business, and stores at most one row per recipient per DedupeKey.
type Event struct {
	BusinessID   int64
	App          string
	EventType    string
	Type         string
	ActorID      int64
	SubjectType  string
	SubjectID    int64
	SubjectTitle string
	ContextLabel string
	ContextColor string
	Title        string
	Body         string
	Link         string
	DedupeKey    string
	// NeedsAction keeps the row under "Needs you" until the work is done.
	NeedsAction bool
	Recipients  []int64
}

// Resolution settles the open needs-action rows about one record once the app
// sees the work done. UserID 0 means every recipient; an empty EventType
// means every event type.
type Resolution struct {
	BusinessID  int64
	App         string
	SubjectType string
	SubjectID   int64
	UserID      int64
	EventType   string
}

// ActorNames returns display names for users of a business; unknown users are
// left out.
type ActorNames = application.ActorNames

// Stored is one recipient's copy of an event, as an app's own inbox shows it.
type Stored struct {
	ID           int64
	EventType    string
	Type         string
	Title        string
	Body         string
	ActorID      int64
	SubjectType  string
	SubjectID    int64
	SubjectTitle string
	ContextLabel string
	ContextColor string
	Link         string
	IsRead       bool
	CreatedAt    time.Time
}

type MemberDirectory = application.MemberDirectory

// WithMembers supplies the business owner and membership lookups Notify needs.
func (m *Module) WithMembers(members MemberDirectory) *Module {
	m.service.SetMemberDirectory(members)
	return m
}

// WithActorNames supplies the names the hub list shows for who did what.
func (m *Module) WithActorNames(names ActorNames) *Module {
	m.service.SetActorNames(names)
	return m
}

func (m *Module) Notify(ctx context.Context, event Event) (int, error) {
	return m.service.Notify(ctx, domain.Event{
		BusinessID:   event.BusinessID,
		App:          event.App,
		EventType:    event.EventType,
		Type:         event.Type,
		ActorID:      event.ActorID,
		SubjectType:  event.SubjectType,
		SubjectID:    event.SubjectID,
		SubjectTitle: event.SubjectTitle,
		ContextLabel: event.ContextLabel,
		ContextColor: event.ContextColor,
		Title:        event.Title,
		Body:         event.Body,
		Link:         event.Link,
		DedupeKey:    event.DedupeKey,
		NeedsAction:  event.NeedsAction,
		Recipients:   event.Recipients,
	})
}

// ResolveSubject marks the matching open needs-action rows done.
func (m *Module) ResolveSubject(ctx context.Context, res Resolution) error {
	return m.service.ResolveSubject(ctx, domain.Resolution{
		BusinessID:  res.BusinessID,
		App:         res.App,
		SubjectType: res.SubjectType,
		SubjectID:   res.SubjectID,
		UserID:      res.UserID,
		EventType:   res.EventType,
	})
}

// ListApp returns one app's notifications for the recipient, newest first,
// with the total for pagination.
func (m *Module) ListApp(ctx context.Context, businessID, userID int64, app string, limit, offset int32) ([]Stored, int64, error) {
	rows, total, err := m.service.ListApp(ctx, businessID, userID, app, limit, offset)
	if err != nil {
		return nil, 0, err
	}
	out := make([]Stored, 0, len(rows))
	for _, n := range rows {
		out = append(out, Stored{
			ID:           n.ID,
			EventType:    n.EventType,
			Type:         n.Type,
			Title:        n.Title,
			Body:         n.Body,
			ActorID:      n.ActorID,
			SubjectType:  n.SubjectType,
			SubjectID:    n.SubjectID,
			SubjectTitle: n.SubjectTitle,
			ContextLabel: n.ContextLabel,
			ContextColor: n.ContextColor,
			Link:         n.Link,
			IsRead:       n.IsRead,
			CreatedAt:    n.CreatedAt,
		})
	}
	return out, total, nil
}

func (m *Module) MarkRead(ctx context.Context, businessID, userID, notificationID int64) error {
	return m.service.MarkRead(ctx, businessID, userID, notificationID)
}

// Preference is one event on one channel, switched on or off.
type Preference struct {
	EventType string
	Channel   string
	Enabled   bool
}

const ChannelInApp = domain.ChannelInApp

// SavePreferences stores someone's own choices, as the settings page does.
func (m *Module) SavePreferences(ctx context.Context, businessID, userID int64, prefs []Preference) error {
	converted := make([]domain.Preference, 0, len(prefs))
	for _, p := range prefs {
		converted = append(converted, domain.Preference{EventType: p.EventType, Channel: p.Channel, Enabled: p.Enabled})
	}
	return m.service.SavePreferences(ctx, businessID, userID, converted, nil)
}

// MarkDone is the recipient pressing Done on a needs-action notification.
func (m *Module) MarkDone(ctx context.Context, businessID, userID, notificationID int64) error {
	return m.service.Resolve(ctx, businessID, userID, notificationID)
}

func (m *Module) MarkAllAppRead(ctx context.Context, businessID, userID int64, app string) error {
	return m.service.MarkAllAppRead(ctx, businessID, userID, app)
}

func (m *Module) RegisterAPI(mux *http.ServeMux) {
	// The dashboard notification socket is a WebSocket upgrade, which the JSON
	// contract cannot carry, so it stays a raw handler.
	mux.HandleFunc("GET /dash/ws", api.ServeDashWS)
	if err := hubnotificationv1.RegisterNotificationServiceServer(
		api.NewNotificationAPI(m.service),
		hubnotificationv1.WithMux(mux),
	); err != nil {
		panic(fmt.Errorf("register hub notification service: %w", err))
	}
}

func (m *Module) GetAnonymousRoutes() []string {
	return []string{"/dash/ws"}
}
