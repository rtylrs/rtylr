package application

import (
	"context"
	"errors"
	"fmt"
	"strconv"
	"strings"
	"time"

	"github.com/voxire/onion/internal/modules/notifications/internal/domain"
	"github.com/voxire/onion/internal/platform/email"
	"github.com/voxire/onion/internal/platform/logger"
	"github.com/voxire/onion/internal/platform/securekey"
)

// Recipient is who an email goes to, and the business it is about.
type Recipient struct {
	Email    string
	Business string
}

// RecipientDirectory resolves a person's address and their business's name.
// It lives outside this module, which owns no account data.
type RecipientDirectory func(ctx context.Context, businessID, userID int64) (Recipient, bool, error)

// Mailer queues one rendered notification email. dedupeKey makes a retry
// safe: the same key is queued at most once.
type Mailer interface {
	Send(ctx context.Context, to string, data email.NotificationsData, dedupeKey string) error
}

// Links are the public origins email links point at.
type Links struct {
	// App is the Portal, where notifications open.
	App string
	// API serves the "stop emails like this" page.
	API string
}

type emailStore interface {
	ListDueEmailRows(ctx context.Context, now time.Time, limit int32) ([]domain.EmailRow, error)
	ClaimEmailRows(ctx context.Context, ids []int64, at time.Time) (int64, error)
	ReleaseEmailRows(ctx context.Context, ids []int64) error
	DropEmailDue(ctx context.Context, ids []int64) error
	DeferEmailDue(ctx context.Context, ids []int64, due time.Time) error
	ListDigestTargets(ctx context.Context, limit, offset int32) ([]domain.DigestTarget, error)
	ListDigestRows(ctx context.Context, businessID, userID int64, since time.Time) ([]domain.EmailRow, error)
	SetLastDigest(ctx context.Context, businessID, userID int64, at time.Time) error
	Language(ctx context.Context, userID int64) (string, error)
	SetLanguage(ctx context.Context, userID int64, language string) error
	SaveUnsubscribeToken(ctx context.Context, tokenHash string, u domain.Unsubscribe) error
	FindUnsubscribeToken(ctx context.Context, tokenHash string, notBefore time.Time) (domain.Unsubscribe, bool, error)
	DeleteUnsubscribeTokensBefore(ctx context.Context, before time.Time) error
}

const (
	dueBatch          = 500
	digestPage        = 200
	unsubscribeMaxAge = 90 * 24 * time.Hour
)

// Languages are the ones emails are written in.
var Languages = map[string]bool{"en": true, "ar": true, "fr": true}

var (
	errNoAddress = errors.New("notifications: recipient has no email address")
	// ErrUnknownLanguage is a language emails are not written in.
	ErrUnknownLanguage = errors.New("notifications: unknown language")
	// ErrUnsubscribeLink is an unknown or expired "stop emails" link.
	ErrUnsubscribeLink = errors.New("notifications: unsubscribe link not found or expired")
)

// SetLinks sets the public origins links point at.
func (s *Service) SetLinks(links Links) { s.links = links }

// SetMail wires email sending; without it no email goes out.
func (s *Service) SetMail(mail Mailer, recipients RecipientDirectory, links Links) {
	s.mail, s.recipients, s.links = mail, recipients, links
}

func (s *Service) emails() (emailStore, bool) {
	store, ok := s.repo.(emailStore)
	return store, ok && s.mail != nil && s.recipients != nil
}

// SendDueEmails sends every instant email that is due, one email per person
// and business with all their pending rows. A row the person already read or
// handled is dropped; a person who switched to the daily summary gets it
// there; during their quiet hours the email waits.
func (s *Service) SendDueEmails(ctx context.Context) error {
	store, ok := s.emails()
	if !ok {
		return nil
	}
	now := s.clock()
	rows, err := store.ListDueEmailRows(ctx, now, dueBatch)
	if err != nil {
		return err
	}
	for _, group := range groupByRecipient(rows) {
		if err := s.sendInstant(ctx, store, group, now); err != nil {
			logger.Ctx(ctx).Error("notifications: instant email failed",
				logger.Int("business_id", int(group[0].BusinessID)), logger.Int("user_id", int(group[0].UserID)), logger.Error(err))
		}
	}
	return nil
}

func groupByRecipient(rows []domain.EmailRow) [][]domain.EmailRow {
	var groups [][]domain.EmailRow
	for _, row := range rows {
		n := len(groups)
		if n > 0 && groups[n-1][0].BusinessID == row.BusinessID && groups[n-1][0].UserID == row.UserID {
			groups[n-1] = append(groups[n-1], row)
			continue
		}
		groups = append(groups, []domain.EmailRow{row})
	}
	return groups
}

func ids(rows []domain.EmailRow) []int64 {
	out := make([]int64, 0, len(rows))
	for _, row := range rows {
		out = append(out, row.ID)
	}
	return out
}

func (s *Service) sendInstant(ctx context.Context, store emailStore, group []domain.EmailRow, now time.Time) error {
	businessID, userID := group[0].BusinessID, group[0].UserID
	settings, err := s.deliverySettings(ctx, businessID, userID)
	if err != nil {
		return err
	}
	if settings.EmailMode == domain.EmailDigest {
		return store.DropEmailDue(ctx, ids(group))
	}
	if until := settings.HoldUntil(now); until.After(now) {
		held, through := splitBreakthrough(group)
		if len(held) > 0 {
			if err := store.DeferEmailDue(ctx, ids(held), until); err != nil {
				return err
			}
		}
		if len(through) == 0 {
			return nil
		}
		group = through
	}
	var live, done []domain.EmailRow
	for _, row := range group {
		if row.IsRead || row.Resolved {
			done = append(done, row)
		} else {
			live = append(live, row)
		}
	}
	if err := store.DropEmailDue(ctx, ids(done)); err != nil {
		return err
	}
	if len(live) == 0 {
		return nil
	}
	return s.claimAndSend(ctx, store, live, now, false)
}

// claimAndSend marks rows as emailed, then queues the email; if queueing
// fails the claim is undone so the next run tries again. A person without an
// address is not retried.
func (s *Service) claimAndSend(ctx context.Context, store emailStore, rows []domain.EmailRow, now time.Time, digest bool) error {
	claimed, err := store.ClaimEmailRows(ctx, ids(rows), now)
	if err != nil || claimed == 0 {
		return err
	}
	err = s.sendEmail(ctx, store, rows, digest)
	switch {
	case errors.Is(err, errNoAddress):
		return store.DropEmailDue(ctx, ids(rows))
	case err != nil:
		if releaseErr := store.ReleaseEmailRows(ctx, ids(rows)); releaseErr != nil {
			return errors.Join(err, releaseErr)
		}
		return err
	}
	return nil
}

// SendDigests sends each daily summary that is due.
func (s *Service) SendDigests(ctx context.Context) error {
	store, ok := s.emails()
	if !ok {
		return nil
	}
	now := s.clock()
	for offset := int32(0); ; offset += digestPage {
		targets, err := store.ListDigestTargets(ctx, digestPage, offset)
		if err != nil {
			return err
		}
		for _, target := range targets {
			if err := s.sendDigest(ctx, store, target, now); err != nil {
				logger.Ctx(ctx).Error("notifications: daily summary failed",
					logger.Int("business_id", int(target.BusinessID)), logger.Int("user_id", int(target.UserID)), logger.Error(err))
			}
		}
		if len(targets) < digestPage {
			return nil
		}
	}
}

func (s *Service) sendDigest(ctx context.Context, store emailStore, target domain.DigestTarget, now time.Time) error {
	due, _ := target.Settings.DigestDue(now, target.LastDigest)
	// A paused person gets today's summary once the pause ends.
	if !due || target.Settings.Paused(now) {
		return nil
	}
	since := now.Add(-24 * time.Hour)
	if target.LastDigest != nil && target.LastDigest.After(since) {
		since = *target.LastDigest
	}
	rows, err := store.ListDigestRows(ctx, target.BusinessID, target.UserID, since)
	if err != nil {
		return err
	}
	if len(rows) > 0 {
		if err := s.claimAndSend(ctx, store, rows, now, true); err != nil {
			return err
		}
	}
	return store.SetLastDigest(ctx, target.BusinessID, target.UserID, now)
}

// CleanUnsubscribeLinks forgets "stop emails" links older than they stay valid.
func (s *Service) CleanUnsubscribeLinks(ctx context.Context) error {
	store, ok := s.repo.(emailStore)
	if !ok {
		return nil
	}
	return store.DeleteUnsubscribeTokensBefore(ctx, s.clock().Add(-unsubscribeMaxAge))
}

func (s *Service) deliverySettings(ctx context.Context, businessID, userID int64) (domain.DeliverySettings, error) {
	store, ok := s.repo.(preferenceStore)
	if !ok {
		return domain.DefaultDeliverySettings(), nil
	}
	return store.GetDeliverySettings(ctx, businessID, userID)
}

func (s *Service) sendEmail(ctx context.Context, store emailStore, rows []domain.EmailRow, digest bool) error {
	businessID, userID := rows[0].BusinessID, rows[0].UserID
	recipient, found, err := s.recipients(ctx, businessID, userID)
	if err != nil {
		return err
	}
	if !found || recipient.Email == "" {
		return errNoAddress
	}
	language, err := store.Language(ctx, userID)
	if err != nil {
		return err
	}
	c := copyFor(language)
	if !Languages[language] {
		language = "en"
	}
	business := recipient.Business
	if business == "" {
		business = "RTYLR"
	}
	names, err := s.namesFor(ctx, businessID, rows)
	if err != nil {
		return err
	}

	data := email.NotificationsData{
		Language:      language,
		OpenURL:       s.links.App + "/notifications",
		OpenLabel:     c.openAll,
		Why:           c.why,
		SettingsURL:   s.links.App + "/settings/notifications",
		SettingsLabel: c.settings,
	}
	seen := map[string]bool{}
	for _, row := range rows {
		markup, plain := c.sentence(row.EventType, row.Title, row.Body, row.ActorID, names[row.ActorID], row.SubjectTitle)
		item := email.NotificationItem{
			Sentence:  markup,
			Quote:     quote(row.EventType, row.Body),
			Meta:      meta(c, row),
			URL:       s.absolute(row.Link),
			OpenLabel: c.open,
		}
		if len(rows) == 1 && !digest {
			// One notification: its sentence is the heading, not repeated below.
			data.Heading, data.Subject = plain, plain
			item.Sentence = ""
		}
		data.Items = append(data.Items, item)
		if label, ok := c.events[row.EventType]; ok && !seen[row.EventType] {
			seen[row.EventType] = true
			link, err := s.unsubscribeLink(ctx, store, domain.Unsubscribe{BusinessID: businessID, UserID: userID, EventType: row.EventType})
			if err != nil {
				return err
			}
			data.Unsubscribe = append(data.Unsubscribe, email.NotificationLink{URL: link, Label: fmt.Sprintf(c.stop, label)})
		}
	}
	switch {
	case digest:
		data.Heading = c.digestHeading
		data.Subject = fmt.Sprintf(c.digestSubject, business)
	case len(rows) > 1:
		data.Heading = fmt.Sprintf(c.manyHeading, len(rows))
		data.Subject = fmt.Sprintf(c.manySubject, len(rows), business)
	}
	key := "notif-email:" + strconv.FormatInt(rows[0].ID, 10) + "-" + strconv.FormatInt(rows[len(rows)-1].ID, 10)
	return s.mail.Send(ctx, recipient.Email, data, key)
}

func (s *Service) namesFor(ctx context.Context, businessID int64, rows []domain.EmailRow) (map[int64]string, error) {
	if s.actorNames == nil {
		return map[int64]string{}, nil
	}
	var actors []int64
	for _, row := range rows {
		if row.ActorID > 0 {
			actors = append(actors, row.ActorID)
		}
	}
	if len(actors) == 0 {
		return map[int64]string{}, nil
	}
	return s.actorNames(ctx, businessID, actors)
}

func meta(c emailCopy, row domain.EmailRow) string {
	app := c.apps[row.App]
	if app == "" {
		app = row.App
	}
	if row.ContextLabel == "" {
		return app
	}
	return app + " · " + row.ContextLabel
}

// absolute turns a stored path into a Portal link. Anything that is not a
// plain path on the Portal is dropped rather than put in an email.
func (s *Service) absolute(link string) string {
	if !strings.HasPrefix(link, "/") || strings.HasPrefix(link, "//") {
		return ""
	}
	return s.links.App + link
}

func (s *Service) unsubscribeLink(ctx context.Context, store emailStore, u domain.Unsubscribe) (string, error) {
	secret, err := securekey.Generate(securekey.Options{RandomBytes: 24})
	if err != nil {
		return "", err
	}
	if err := store.SaveUnsubscribeToken(ctx, secret.Hash, u); err != nil {
		return "", err
	}
	return s.links.API + "/hub/notification/v1/unsubscribe?token=" + secret.Plaintext, nil
}

// UnsubscribeTarget is what a "stop emails like this" link would turn off,
// for the confirmation page.
func (s *Service) UnsubscribeTarget(ctx context.Context, token string) (domain.Unsubscribe, string, error) {
	store, ok := s.repo.(emailStore)
	if !ok {
		return domain.Unsubscribe{}, "", ErrNotConfigured
	}
	if token == "" || len(token) > 128 {
		return domain.Unsubscribe{}, "", ErrUnsubscribeLink
	}
	u, found, err := store.FindUnsubscribeToken(ctx, securekey.Hash(token), s.clock().Add(-unsubscribeMaxAge))
	if err != nil {
		return domain.Unsubscribe{}, "", err
	}
	if !found {
		return domain.Unsubscribe{}, "", ErrUnsubscribeLink
	}
	language, err := store.Language(ctx, u.UserID)
	if err != nil {
		return domain.Unsubscribe{}, "", err
	}
	return u, language, nil
}

// Unsubscribe turns email off for the link's event, for that person in that
// business, as if they had switched it off in their settings.
func (s *Service) Unsubscribe(ctx context.Context, token string) (domain.Unsubscribe, string, error) {
	u, language, err := s.UnsubscribeTarget(ctx, token)
	if err != nil {
		return u, language, err
	}
	err = s.SavePreferences(ctx, u.BusinessID, u.UserID, []domain.Preference{
		{EventType: u.EventType, Channel: domain.ChannelEmail, Enabled: false},
	}, nil)
	return u, language, err
}

// EventLabel names an event in a language, for the unsubscribe page.
func EventLabel(language, eventType string) string {
	if label, ok := copyFor(language).events[eventType]; ok {
		return label
	}
	return eventType
}

// Language is the language the person's emails are written in.
func (s *Service) Language(ctx context.Context, userID int64) (string, error) {
	store, ok := s.repo.(emailStore)
	if !ok {
		return "", ErrNotConfigured
	}
	language, err := store.Language(ctx, userID)
	if err != nil || !Languages[language] {
		return "en", err
	}
	return language, nil
}

// SetLanguage records the language the person reads RTYLR in.
func (s *Service) SetLanguage(ctx context.Context, userID int64, language string) error {
	store, ok := s.repo.(emailStore)
	if !ok {
		return ErrNotConfigured
	}
	if !Languages[language] {
		return ErrUnknownLanguage
	}
	return store.SetLanguage(ctx, userID, language)
}
