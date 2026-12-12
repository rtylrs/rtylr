package application_test

import (
	"context"
	"database/sql"
	"errors"
	"strings"
	"sync"
	"testing"
	"time"

	"github.com/voxire/onion/internal/modules/notifications/internal/application"
	"github.com/voxire/onion/internal/modules/notifications/internal/domain"
	"github.com/voxire/onion/internal/modules/notifications/internal/infrastructure"
	"github.com/voxire/onion/internal/modules/organization/scopes"
	"github.com/voxire/onion/internal/platform/email"
	"github.com/voxire/onion/internal/testutil"
)

type sentEmail struct {
	to   string
	data email.NotificationsData
	key  string
}

type fakeMailer struct {
	mu   sync.Mutex
	sent []sentEmail
	fail error
}

func (f *fakeMailer) Send(_ context.Context, to string, data email.NotificationsData, key string) error {
	f.mu.Lock()
	defer f.mu.Unlock()
	if f.fail != nil {
		return f.fail
	}
	f.sent = append(f.sent, sentEmail{to: to, data: data, key: key})
	return nil
}

type emailHarness struct {
	t     *testing.T
	ctx   context.Context
	db    *sql.DB
	svc   *application.Service
	mail  *fakeMailer
	now   time.Time
	biz   int64
	addr  string
	known bool
}

func newEmailHarness(t *testing.T) *emailHarness {
	t.Helper()
	db := testutil.OpenDB(t)
	ctx := context.Background()
	h := &emailHarness{t: t, ctx: ctx, db: db, mail: &fakeMailer{}, now: time.Now().UTC().Truncate(time.Second), addr: "owner@example.test", known: true}
	h.biz = newBusiness(ctx, t, db)
	h.svc = application.NewService(ctx, infrastructure.NewRepository(db))
	h.svc.SetMemberDirectory(scopes.NewReader(db))
	h.svc.SetClock(func() time.Time { return h.now })
	h.svc.SetActorNames(func(context.Context, int64, []int64) (map[int64]string, error) {
		return map[int64]string{prefStranger: "Rana Haddad"}, nil
	})
	h.svc.SetMail(h.mail, func(_ context.Context, businessID, userID int64) (application.Recipient, bool, error) {
		// SendDueEmails reads due rows for every business. Only this test's
		// business has a recipient, so rows other tests left due are never
		// mailed and counted here.
		if !h.known || businessID != h.biz {
			return application.Recipient{}, false, nil
		}
		return application.Recipient{Email: h.addr, Business: "Cedar Bakery"}, true, nil
	}, application.Links{App: "https://portal.example.test", API: "https://api.example.test"})
	t.Cleanup(func() {
		_, _ = db.ExecContext(context.Background(), "DELETE FROM hub_notification_profiles WHERE user_id = ?", prefOwner)
	})
	return h
}

func (h *emailHarness) notify(eventType string, subjectID int64) int64 {
	h.t.Helper()
	created, err := h.svc.Notify(h.ctx, domain.Event{
		BusinessID: h.biz, App: "flow", EventType: eventType, Title: "Assigned to you", Body: "Before Friday",
		ActorID: prefStranger, SubjectType: "task", SubjectID: subjectID, SubjectTitle: "Order winter stock",
		ContextLabel: "Storefront", Link: "/flow/task/9", Recipients: []int64{prefOwner},
	})
	if err != nil {
		h.t.Fatalf("Notify: %v", err)
	}
	_ = created // 0 for a row stored only for email
	return ownRowID(h.ctx, h.t, h.db, h.biz, subjectID)
}

func (h *emailHarness) at(offset time.Duration) { h.now = h.now.Add(offset) }

func (h *emailHarness) sendDue() {
	h.t.Helper()
	if err := h.svc.SendDueEmails(h.ctx); err != nil {
		h.t.Fatalf("SendDueEmails: %v", err)
	}
}

func (h *emailHarness) emailedAt(id int64) sql.NullTime {
	h.t.Helper()
	var at sql.NullTime
	if err := h.db.QueryRowContext(h.ctx, "SELECT emailed_at FROM hub_notifications WHERE id = ?", id).Scan(&at); err != nil {
		h.t.Fatalf("read emailed_at: %v", err)
	}
	return at
}

func (h *emailHarness) setDelivery(change func(*domain.DeliverySettings)) {
	h.t.Helper()
	d := domain.DefaultDeliverySettings()
	change(&d)
	if err := h.svc.SavePreferences(h.ctx, h.biz, prefOwner, nil, &d); err != nil {
		h.t.Fatalf("save delivery settings: %v", err)
	}
}

func TestInstantEmailWaitsTheGraceThenSendsOnce(t *testing.T) {
	h := newEmailHarness(t)
	id := h.notify("flow.task.assigned", 9)

	h.at(4 * time.Minute)
	h.sendDue()
	if len(h.mail.sent) != 0 {
		t.Fatalf("sent %d emails inside the grace period", len(h.mail.sent))
	}

	h.at(2 * time.Minute)
	h.sendDue()
	if len(h.mail.sent) != 1 {
		t.Fatalf("sent %d emails after the grace period, want 1", len(h.mail.sent))
	}
	got := h.mail.sent[0]
	if got.to != "owner@example.test" || got.data.Subject != "Rana Haddad assigned you Order winter stock" {
		t.Errorf("email to %q with subject %q", got.to, got.data.Subject)
	}
	if got.data.Heading != got.data.Subject || got.data.Items[0].Sentence != "" {
		t.Errorf("a single notification repeats its sentence: heading %q, item %q", got.data.Heading, got.data.Items[0].Sentence)
	}
	if len(got.data.Items) != 1 || got.data.Items[0].URL != "https://portal.example.test/flow/task/9" {
		t.Errorf("items = %+v, want one linking to the task", got.data.Items)
	}
	if len(got.data.Unsubscribe) != 1 || !strings.HasPrefix(got.data.Unsubscribe[0].URL, "https://api.example.test/hub/notification/v1/unsubscribe?token=") {
		t.Errorf("unsubscribe = %+v", got.data.Unsubscribe)
	}
	if !h.emailedAt(id).Valid {
		t.Error("the row was not marked as emailed")
	}

	h.at(time.Minute)
	h.sendDue()
	if len(h.mail.sent) != 1 {
		t.Fatalf("sent the same notification %d times", len(h.mail.sent))
	}
}

func TestReadInTheAppMeansNoEmail(t *testing.T) {
	h := newEmailHarness(t)
	id := h.notify("flow.task.assigned", 10)
	if err := h.svc.MarkRead(h.ctx, h.biz, prefOwner, id); err != nil {
		t.Fatalf("MarkRead: %v", err)
	}
	h.at(10 * time.Minute)
	h.sendDue()
	if len(h.mail.sent) != 0 || h.emailedAt(id).Valid {
		t.Fatalf("emailed a notification already read in the app")
	}
}

func TestPendingNotificationsGoOutAsOneEmail(t *testing.T) {
	h := newEmailHarness(t)
	h.notify("flow.task.assigned", 11)
	h.notify("flow.task.mentioned", 12)
	h.at(10 * time.Minute)
	h.sendDue()
	if len(h.mail.sent) != 1 {
		t.Fatalf("sent %d emails, want one bundle", len(h.mail.sent))
	}
	got := h.mail.sent[0].data
	if len(got.Items) != 2 || got.Subject != "2 new notifications in Cedar Bakery" {
		t.Errorf("bundle subject %q with %d items", got.Subject, len(got.Items))
	}
	if len(got.Unsubscribe) != 2 {
		t.Errorf("got %d unsubscribe links, want one per kind of event", len(got.Unsubscribe))
	}
}

func TestQuietHoursHoldTheEmail(t *testing.T) {
	h := newEmailHarness(t)
	local := h.now.Add(6 * time.Minute)
	h.setDelivery(func(d *domain.DeliverySettings) {
		d.QuietEnabled = true
		d.QuietStart = local.Add(-time.Hour).Format("15:04")
		d.QuietEnd = local.Add(time.Hour).Format("15:04")
		d.QuietDays = 127
	})
	id := h.notify("flow.task.assigned", 13)
	var due sql.NullTime
	if err := h.db.QueryRowContext(h.ctx, "SELECT email_due_at FROM hub_notifications WHERE id = ?", id).Scan(&due); err != nil {
		t.Fatal(err)
	}
	if !due.Valid || due.Time.Before(local.Add(30*time.Minute)) {
		t.Fatalf("due at %v, want after quiet hours end", due)
	}
	h.at(10 * time.Minute)
	h.sendDue()
	if len(h.mail.sent) != 0 {
		t.Fatal("emailed during quiet hours")
	}
}

func TestDailySummaryGoesOutOnceAtTheChosenTime(t *testing.T) {
	h := newEmailHarness(t)
	h.setDelivery(func(d *domain.DeliverySettings) {
		d.EmailMode = domain.EmailDigest
		d.DigestTime = "00:00"
		d.Timezone = "UTC"
	})
	id := h.notify("flow.task.assigned", 14)
	h.at(10 * time.Minute)
	h.sendDue()
	if len(h.mail.sent) != 0 {
		t.Fatal("an instant email went out for a daily-summary reader")
	}
	if err := h.svc.SendDigests(h.ctx); err != nil {
		t.Fatalf("SendDigests: %v", err)
	}
	if len(h.mail.sent) != 1 || h.mail.sent[0].data.Subject != "Your daily summary for Cedar Bakery" {
		t.Fatalf("summary emails = %+v", h.mail.sent)
	}
	if !h.emailedAt(id).Valid {
		t.Error("the summarised row was not marked as emailed")
	}
	h.at(time.Hour)
	if err := h.svc.SendDigests(h.ctx); err != nil {
		t.Fatal(err)
	}
	if len(h.mail.sent) != 1 {
		t.Fatalf("sent %d summaries on the same day", len(h.mail.sent))
	}
}

func TestEmailOnlyRowsStayOutOfTheBell(t *testing.T) {
	h := newEmailHarness(t)
	if err := h.svc.SavePreferences(h.ctx, h.biz, prefOwner, []domain.Preference{
		{EventType: "flow.task.assigned", Channel: domain.ChannelInApp, Enabled: false},
	}, nil); err != nil {
		t.Fatal(err)
	}
	h.notify("flow.task.assigned", 15)
	page, err := h.svc.ListPage(h.ctx, h.biz, prefOwner, domain.ListFilter{}, 50, "")
	if err != nil {
		t.Fatal(err)
	}
	if len(page.Notifications) != 0 {
		t.Fatalf("the bell shows %d rows for an event turned off in the app", len(page.Notifications))
	}
	h.at(10 * time.Minute)
	h.sendDue()
	if len(h.mail.sent) != 1 {
		t.Fatalf("sent %d emails, want the email the person still wants", len(h.mail.sent))
	}
}

func TestEmailOffStoresNoEmail(t *testing.T) {
	h := newEmailHarness(t)
	if err := h.svc.SavePreferences(h.ctx, h.biz, prefOwner, []domain.Preference{
		{EventType: "flow.task.assigned", Channel: domain.ChannelEmail, Enabled: false},
	}, nil); err != nil {
		t.Fatal(err)
	}
	h.notify("flow.task.assigned", 16)
	h.at(10 * time.Minute)
	h.sendDue()
	if len(h.mail.sent) != 0 {
		t.Fatal("emailed an event whose email was turned off")
	}
}

func TestAFailedQueueIsRetriedAndNoAddressIsDropped(t *testing.T) {
	h := newEmailHarness(t)
	id := h.notify("flow.task.assigned", 17)
	h.mail.fail = errors.New("queue down")
	h.at(10 * time.Minute)
	h.sendDue()
	if h.emailedAt(id).Valid {
		t.Fatal("a row whose email failed stayed marked as emailed")
	}
	h.mail.fail = nil
	h.at(time.Minute)
	h.sendDue()
	if len(h.mail.sent) != 1 {
		t.Fatalf("the retry sent %d emails, want 1", len(h.mail.sent))
	}

	other := h.notify("flow.task.mentioned", 18)
	h.known = false
	h.at(10 * time.Minute)
	h.sendDue()
	var due sql.NullTime
	if err := h.db.QueryRowContext(h.ctx, "SELECT email_due_at FROM hub_notifications WHERE id = ?", other).Scan(&due); err != nil {
		t.Fatal(err)
	}
	if due.Valid {
		t.Error("a person without an address stays queued for email forever")
	}
}

func TestArabicReaderGetsArabicEmail(t *testing.T) {
	h := newEmailHarness(t)
	if err := h.svc.SetLanguage(h.ctx, prefOwner, "ar"); err != nil {
		t.Fatal(err)
	}
	h.notify("flow.task.assigned", 19)
	h.at(10 * time.Minute)
	h.sendDue()
	if len(h.mail.sent) != 1 {
		t.Fatal("no email")
	}
	got := h.mail.sent[0].data
	if got.Language != "ar" || got.Subject != "مهمة مسندة إليك من Rana Haddad: Order winter stock" {
		t.Errorf("language %q subject %q", got.Language, got.Subject)
	}
	if err := h.svc.SetLanguage(h.ctx, prefOwner, "de"); !errors.Is(err, application.ErrUnknownLanguage) {
		t.Errorf("SetLanguage(de) error = %v, want ErrUnknownLanguage", err)
	}
}

func TestUnsubscribeLinkTurnsThatEmailOff(t *testing.T) {
	h := newEmailHarness(t)
	h.notify("flow.task.assigned", 20)
	h.at(10 * time.Minute)
	h.sendDue()
	link := h.mail.sent[0].data.Unsubscribe[0].URL
	token := link[strings.Index(link, "token=")+len("token="):]

	if _, _, err := h.svc.Unsubscribe(h.ctx, "not-a-token"); !errors.Is(err, application.ErrUnsubscribeLink) {
		t.Fatalf("unknown token error = %v", err)
	}
	u, _, err := h.svc.Unsubscribe(h.ctx, token)
	if err != nil || u.EventType != "flow.task.assigned" || u.BusinessID != h.biz {
		t.Fatalf("Unsubscribe = %+v, %v", u, err)
	}
	prefs, err := h.svc.GetPreferences(h.ctx, h.biz, prefOwner)
	if err != nil {
		t.Fatal(err)
	}
	for _, p := range prefs.Mine {
		if p.EventType == "flow.task.assigned" && p.Channel == domain.ChannelEmail && p.Enabled {
			t.Error("email for assignments is still on after unsubscribing")
		}
		if p.EventType == "flow.task.assigned" && p.Channel == domain.ChannelInApp && !p.Enabled {
			t.Error("unsubscribing from email turned the bell off too")
		}
	}

	// A link stops working after 90 days.
	h.at(91 * 24 * time.Hour)
	if _, _, err := h.svc.UnsubscribeTarget(h.ctx, token); !errors.Is(err, application.ErrUnsubscribeLink) {
		t.Errorf("expired link error = %v", err)
	}
}
