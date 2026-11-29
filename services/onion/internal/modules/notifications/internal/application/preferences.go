package application

import (
	"context"
	"errors"
	"fmt"
	"regexp"
	"time"

	"github.com/voxire/onion/internal/modules/notifications/internal/domain"
	"github.com/voxire/onion/internal/platform/wsbus"
)

type preferenceStore interface {
	ListUserPreferences(ctx context.Context, businessID, userID int64) ([]domain.Preference, error)
	ListWorkspaceDefaults(ctx context.Context, businessID int64) ([]domain.Preference, error)
	ChannelEnabled(ctx context.Context, businessID, userID int64, eventType, channel string) (bool, error)
	SaveUserPreferences(ctx context.Context, businessID, userID int64, prefs []domain.Preference) error
	SaveWorkspaceDefaults(ctx context.Context, businessID, updatedBy int64, prefs []domain.Preference) error
	ResetUserPreferences(ctx context.Context, businessID, userID int64) error
	GetDeliverySettings(ctx context.Context, businessID, userID int64) (domain.DeliverySettings, error)
	SaveDeliverySettings(ctx context.Context, businessID, userID int64, settings domain.DeliverySettings) error
	ListMutes(ctx context.Context, businessID, userID int64) ([]domain.Mute, error)
	IsMuted(ctx context.Context, businessID, userID int64, app, subjectType string, subjectID int64) (bool, error)
	MuteNotificationSubject(ctx context.Context, businessID, userID, notificationID int64) (bool, error)
	Unmute(ctx context.Context, businessID, userID int64, app, subjectType string, subjectID int64) error
	Snooze(ctx context.Context, businessID, userID, notificationID int64, until *time.Time) (bool, error)
	ListSnoozed(ctx context.Context, businessID, userID int64) ([]domain.Notification, error)
}

var (
	// ErrInvalidPreference is a choice for an unknown event or channel, or a
	// setting outside what the page offers.
	ErrInvalidPreference = errors.New("notifications: invalid preference")
	// ErrNotificationNotFound covers both a missing row and someone else's.
	ErrNotificationNotFound = errors.New("notifications: notification not found")
)

// maxSnooze bounds how far ahead a notification can be put off, so a
// mistaken date cannot hide it for good.
const maxSnooze = 30 * 24 * time.Hour

const maxPreferencesPerSave = 200

func (s *Service) prefs() (preferenceStore, error) {
	store, ok := s.repo.(preferenceStore)
	if !ok {
		return nil, ErrNotConfigured
	}
	return store, nil
}

// Preferences is everything the settings page shows for one person.
type Preferences struct {
	Mine      []domain.EffectivePreference
	Workspace []domain.EffectivePreference
	Delivery  domain.DeliverySettings
}

// GetPreferences resolves every catalogue event on every channel for the
// person, and the workspace defaults beside them.
func (s *Service) GetPreferences(ctx context.Context, businessID, userID int64) (Preferences, error) {
	store, err := s.prefs()
	if err != nil {
		return Preferences{}, err
	}
	own, err := store.ListUserPreferences(ctx, businessID, userID)
	if err != nil {
		return Preferences{}, err
	}
	workspace, err := store.ListWorkspaceDefaults(ctx, businessID)
	if err != nil {
		return Preferences{}, err
	}
	delivery, err := store.GetDeliverySettings(ctx, businessID, userID)
	if err != nil {
		return Preferences{}, err
	}
	ownByKey := indexPreferences(own)
	workspaceByKey := indexPreferences(workspace)

	out := Preferences{Delivery: delivery}
	for _, event := range domain.Catalog {
		for _, channel := range domain.Channels {
			key := event.Type + "|" + channel
			base, source := event.Defaults[channel], domain.SourceBuiltIn
			if v, ok := workspaceByKey[key]; ok {
				base, source = v, domain.SourceWorkspace
			}
			out.Workspace = append(out.Workspace, domain.EffectivePreference{
				EventType: event.Type, Channel: channel, Enabled: base, Source: source, Workspace: base,
			})
			mine := domain.EffectivePreference{EventType: event.Type, Channel: channel, Enabled: base, Source: source, Workspace: base}
			if v, ok := ownByKey[key]; ok {
				mine.Enabled, mine.Source = v, domain.SourceUser
			}
			out.Mine = append(out.Mine, mine)
		}
	}
	return out, nil
}

func indexPreferences(prefs []domain.Preference) map[string]bool {
	out := make(map[string]bool, len(prefs))
	for _, p := range prefs {
		out[p.EventType+"|"+p.Channel] = p.Enabled
	}
	return out
}

func validatePreferences(prefs []domain.Preference) error {
	if len(prefs) > maxPreferencesPerSave {
		return fmt.Errorf("%w: too many choices", ErrInvalidPreference)
	}
	for _, p := range prefs {
		if _, ok := domain.CatalogEntry(p.EventType); !ok {
			return fmt.Errorf("%w: unknown event %q", ErrInvalidPreference, p.EventType)
		}
		if !domain.ValidChannel(p.Channel) {
			return fmt.Errorf("%w: unknown channel %q", ErrInvalidPreference, p.Channel)
		}
	}
	return nil
}

// SavePreferences stores the person's own choices. The caller checks nothing
// here beyond who they are: anyone may set their own notifications.
func (s *Service) SavePreferences(ctx context.Context, businessID, userID int64, prefs []domain.Preference, delivery *domain.DeliverySettings) error {
	store, err := s.prefs()
	if err != nil {
		return err
	}
	if err := validatePreferences(prefs); err != nil {
		return err
	}
	if delivery != nil {
		if err := ValidateDelivery(*delivery); err != nil {
			return err
		}
	}
	if len(prefs) > 0 {
		if err := store.SaveUserPreferences(ctx, businessID, userID, prefs); err != nil {
			return err
		}
	}
	if delivery != nil {
		if err := store.SaveDeliverySettings(ctx, businessID, userID, *delivery); err != nil {
			return err
		}
	}
	return nil
}

// SaveWorkspaceDefaults stores the business's starting choices. The API only
// calls it for a business owner or admin.
func (s *Service) SaveWorkspaceDefaults(ctx context.Context, businessID, adminID int64, prefs []domain.Preference) error {
	store, err := s.prefs()
	if err != nil {
		return err
	}
	if err := validatePreferences(prefs); err != nil {
		return err
	}
	if len(prefs) == 0 {
		return nil
	}
	return store.SaveWorkspaceDefaults(ctx, businessID, adminID, prefs)
}

// ResetPreferences drops the person's own choices, so the workspace defaults
// apply again. Delivery settings are kept.
func (s *Service) ResetPreferences(ctx context.Context, businessID, userID int64) error {
	store, err := s.prefs()
	if err != nil {
		return err
	}
	return store.ResetUserPreferences(ctx, businessID, userID)
}

var clockTime = regexp.MustCompile(`^([01][0-9]|2[0-3]):[0-5][0-9]$`)

// ValidateDelivery checks the email rhythm and quiet hours.
func ValidateDelivery(d domain.DeliverySettings) error {
	if d.EmailMode != domain.EmailInstant && d.EmailMode != domain.EmailDigest {
		return fmt.Errorf("%w: email mode", ErrInvalidPreference)
	}
	for _, t := range []string{d.DigestTime, d.QuietStart, d.QuietEnd} {
		if !clockTime.MatchString(t) {
			return fmt.Errorf("%w: time %q", ErrInvalidPreference, t)
		}
	}
	if d.QuietDays > 127 {
		return fmt.Errorf("%w: quiet days", ErrInvalidPreference)
	}
	if d.Timezone == "" || len(d.Timezone) > 64 {
		return fmt.Errorf("%w: time zone", ErrInvalidPreference)
	}
	if _, err := time.LoadLocation(d.Timezone); err != nil {
		return fmt.Errorf("%w: time zone %q", ErrInvalidPreference, d.Timezone)
	}
	return nil
}

// delivery is where one notification goes for one recipient.
type delivery struct {
	inApp    bool
	email    bool
	emailDue *time.Time
	push     bool
	pushDue  *time.Time
	// breakthrough skips quiet hours and a pause.
	breakthrough bool
}

// route decides where an event reaches a recipient: nowhere if they muted its
// record, otherwise each channel they left on. An instant email is due after
// the grace period and outside quiet hours; a daily-summary email has no due
// time of its own. A service without a preference store shows everything in
// the app and sends no email.
func (s *Service) route(ctx context.Context, event domain.Event, recipient int64) (delivery, error) {
	store, ok := s.repo.(preferenceStore)
	if !ok {
		return delivery{inApp: true}, nil
	}
	if event.SubjectType != "" && event.SubjectID > 0 {
		muted, err := store.IsMuted(ctx, event.BusinessID, recipient, event.App, event.SubjectType, event.SubjectID)
		if err != nil || muted {
			return delivery{}, err
		}
	}
	inApp, err := store.ChannelEnabled(ctx, event.BusinessID, recipient, event.EventType, domain.ChannelInApp)
	if err != nil {
		return delivery{}, err
	}
	email, err := store.ChannelEnabled(ctx, event.BusinessID, recipient, event.EventType, domain.ChannelEmail)
	if err != nil {
		return delivery{}, err
	}
	push := false
	if s.push != nil {
		if push, err = store.ChannelEnabled(ctx, event.BusinessID, recipient, event.EventType, domain.ChannelPush); err != nil {
			return delivery{}, err
		}
	}
	route := delivery{inApp: inApp, email: email, push: push}
	if email || push {
		settings, err := store.GetDeliverySettings(ctx, event.BusinessID, recipient)
		if err != nil {
			return delivery{}, err
		}
		through, err := s.breaksThrough(ctx, event, recipient)
		if err != nil {
			return delivery{}, err
		}
		route.breakthrough = through
		now := s.clock()
		if email && settings.EmailMode != domain.EmailDigest {
			due := settings.InstantEmailDue(now)
			if through {
				due = now.Add(domain.EmailGrace)
			}
			route.emailDue = &due
		}
		if push {
			due := settings.PushDue(now)
			if through {
				due = now.Add(domain.PushGrace)
			}
			route.pushDue = &due
		}
	}
	return route, nil
}

// Muted is what the person has muted or snoozed.
type Muted struct {
	Mutes   []domain.Mute
	Snoozed []domain.Notification
}

func (s *Service) ListMuted(ctx context.Context, businessID, userID int64) (Muted, error) {
	store, err := s.prefs()
	if err != nil {
		return Muted{}, err
	}
	mutes, err := store.ListMutes(ctx, businessID, userID)
	if err != nil {
		return Muted{}, err
	}
	snoozed, err := store.ListSnoozed(ctx, businessID, userID)
	if err != nil {
		return Muted{}, err
	}
	return Muted{Mutes: mutes, Snoozed: snoozed}, nil
}

// MuteSubject stops notifications about the record one of the person's own
// notifications is about.
func (s *Service) MuteSubject(ctx context.Context, businessID, userID, notificationID int64) error {
	store, err := s.prefs()
	if err != nil {
		return err
	}
	ok, err := store.MuteNotificationSubject(ctx, businessID, userID, notificationID)
	if err != nil {
		return err
	}
	if !ok {
		return ErrNotificationNotFound
	}
	return nil
}

func (s *Service) Unmute(ctx context.Context, businessID, userID int64, app, subjectType string, subjectID int64) error {
	store, err := s.prefs()
	if err != nil {
		return err
	}
	if app == "" || subjectType == "" || subjectID <= 0 {
		return fmt.Errorf("%w: app and record are required", ErrInvalidPreference)
	}
	return store.Unmute(ctx, businessID, userID, app, subjectType, subjectID)
}

// Snooze hides one of the person's notifications until a time in the next 30
// days. A nil time brings it back now, unread.
func (s *Service) Snooze(ctx context.Context, businessID, userID, notificationID int64, until *time.Time, now time.Time) error {
	store, err := s.prefs()
	if err != nil {
		return err
	}
	if until != nil && (!until.After(now) || until.Sub(now) > maxSnooze) {
		return fmt.Errorf("%w: snooze must end within 30 days", ErrInvalidPreference)
	}
	ok, err := store.Snooze(ctx, businessID, userID, notificationID, until)
	if err != nil {
		return err
	}
	if !ok {
		return ErrNotificationNotFound
	}
	invalidateNotificationsScope(ctx, businessID, userID)
	wsbus.Publish(wsbus.Event{
		Topic:    fmt.Sprintf("user:%d", userID),
		Type:     "notification.updated",
		EntityID: userID,
	})
	return nil
}
