package domain

import "time"

// ListFilter narrows the reader's list. The zero value lists everything that
// is not snoozed, newest first.
type ListFilter struct {
	// App keeps one app's notifications, for example flow.
	App string
	// Kind keeps one kind of event by the last part of its type, for example
	// mentioned or assigned.
	Kind string
	// Unread keeps unread notifications only.
	Unread bool
	// Done lists the Done history instead: needs-action notifications that
	// were handled in the last DoneHistory.
	Done bool
	// DoneSince is where the Done history starts; the service sets it.
	DoneSince *time.Time
	// NeedsYou keeps what still waits for the reader: it needs action and is
	// not resolved yet, read or unread.
	NeedsYou bool
}

// DoneHistory is how far back the Done list goes.
const DoneHistory = 30 * 24 * time.Hour

// FilterKinds are the kinds a list can be narrowed to.
var FilterKinds = map[string]bool{
	"assigned": true, "mentioned": true, "commented": true, "status_changed": true, "due_soon": true,
}

// Bulk actions on several of a person's notifications at once.
const (
	BulkRead   = "read"
	BulkUnread = "unread"
	BulkDone   = "done"
	BulkSnooze = "snooze"
)

// Channels a notification can reach someone on.
const (
	ChannelInApp = "in_app"
	ChannelEmail = "email"
	ChannelPush  = "push"
)

var Channels = []string{ChannelInApp, ChannelEmail, ChannelPush}

// CatalogEvent is one kind of notification people can turn on or off, with
// the choice everyone starts with on each channel.
type CatalogEvent struct {
	Type     string
	App      string
	Defaults map[string]bool
}

func defaults(inApp, email, push bool) map[string]bool {
	return map[string]bool{ChannelInApp: inApp, ChannelEmail: email, ChannelPush: push}
}

// Catalog lists the events the settings page offers, in display order.
var Catalog = []CatalogEvent{
	{Type: "flow.task.assigned", App: "flow", Defaults: defaults(true, true, true)},
	{Type: "flow.task.mentioned", App: "flow", Defaults: defaults(true, true, true)},
	{Type: "flow.task.due_soon", App: "flow", Defaults: defaults(true, true, true)},
	{Type: "flow.task.keyword", App: "flow", Defaults: defaults(true, false, true)},
	{Type: "flow.task.commented", App: "flow", Defaults: defaults(true, false, false)},
	{Type: "flow.task.unblocked", App: "flow", Defaults: defaults(true, false, false)},
	{Type: "flow.task.status_changed", App: "flow", Defaults: defaults(true, false, false)},
	{Type: "flow.task.reassigned", App: "flow", Defaults: defaults(true, false, false)},
	{Type: "flow.task.due_changed", App: "flow", Defaults: defaults(true, false, false)},

	{Type: "hr.leave.requested", App: "hr", Defaults: defaults(true, true, true)},
	{Type: "hr.leave.approved", App: "hr", Defaults: defaults(true, true, true)},
	{Type: "hr.leave.rejected", App: "hr", Defaults: defaults(true, true, true)},

	{Type: "finance.invoice.overdue", App: "finance", Defaults: defaults(true, true, false)},
	{Type: "finance.invoice.payment_received", App: "finance", Defaults: defaults(true, false, false)},

	{Type: "crm.lead.assigned", App: "crm", Defaults: defaults(true, true, true)},
	{Type: "crm.lead.imported", App: "crm", Defaults: defaults(true, true, false)},
	{Type: "crm.lead.captured", App: "crm", Defaults: defaults(true, true, false)},
	{Type: "crm.deal.assigned", App: "crm", Defaults: defaults(true, true, true)},
	{Type: "crm.deal.stage_changed", App: "crm", Defaults: defaults(true, false, false)},

	{Type: "recruit.application.received", App: "recruit", Defaults: defaults(true, true, false)},
}

// CatalogEntry finds an event in the catalogue.
func CatalogEntry(eventType string) (CatalogEvent, bool) {
	for _, e := range Catalog {
		if e.Type == eventType {
			return e, true
		}
	}
	return CatalogEvent{}, false
}

// BuiltInDefault is the starting choice for an event on a channel. Events
// outside the catalogue are shown in the app and sent nowhere else.
func BuiltInDefault(eventType, channel string) bool {
	if e, ok := CatalogEntry(eventType); ok {
		return e.Defaults[channel]
	}
	return channel == ChannelInApp
}

func ValidChannel(channel string) bool {
	for _, c := range Channels {
		if c == channel {
			return true
		}
	}
	return false
}

// Preference is a choice for one event on one channel.
type Preference struct {
	EventType string
	Channel   string
	Enabled   bool
}

// EffectivePreference is what applies to someone and where it came from:
// their own choice, the workspace default, or the built-in default.
type EffectivePreference struct {
	EventType string
	Channel   string
	Enabled   bool
	Source    string
	// Workspace is what applies when the person has made no choice.
	Workspace bool
}

const (
	SourceUser      = "user"
	SourceWorkspace = "workspace"
	SourceBuiltIn   = "default"
)

const (
	EmailInstant = "instant"
	EmailDigest  = "digest"
)

// DeliverySettings say when email and push may reach someone.
type DeliverySettings struct {
	EmailMode    string
	DigestTime   string
	Timezone     string
	QuietEnabled bool
	QuietStart   string
	QuietEnd     string
	// QuietDays has bit 0 for Sunday through bit 6 for Saturday.
	QuietDays uint8
	// PausedUntil holds email and push until then; the bell still fills.
	PausedUntil *time.Time
}

func DefaultDeliverySettings() DeliverySettings {
	return DeliverySettings{
		EmailMode: EmailInstant, DigestTime: "08:00", Timezone: "UTC",
		QuietStart: "20:00", QuietEnd: "08:00", QuietDays: 127,
	}
}

// Mute is a record someone no longer wants to hear about.
type Mute struct {
	App          string
	SubjectType  string
	SubjectID    int64
	SubjectTitle string
	ContextLabel string
	CreatedAt    time.Time
}
