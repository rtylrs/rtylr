package infrastructure

import (
	"context"
	"database/sql"

	"github.com/voxire/onion/internal/platform/email"
)

// Mailer queues notification emails on the shared email queue, which sends
// them through the configured provider with retries.
type Mailer struct{ db *sql.DB }

func NewMailer(db *sql.DB) Mailer { return Mailer{db: db} }

func (m Mailer) Send(ctx context.Context, to string, data email.NotificationsData, dedupeKey string) error {
	return email.EnqueueTemplate(ctx, m.db, email.PriorityNormal, to, data.Subject,
		email.TemplateNotifications, data, email.WithDedupeKey(dedupeKey))
}
