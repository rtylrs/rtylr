package time_off

import "github.com/voxire/onion/internal/modules/hr/time_off/internal/domain"

// TimeOffNotice is one thing to tell people about a time-off request.
type TimeOffNotice = domain.TimeOffNotice

// TimeOffNotifier delivers time-off notices; an adapter over notifications.
type TimeOffNotifier = domain.TimeOffNotifier

// Time-off notification events.
const (
	TimeOffRequested = domain.TimeOffRequested
	TimeOffApproved  = domain.TimeOffApproved
	TimeOffRejected  = domain.TimeOffRejected
)

// SetNotifier lets requests reach the people who can approve them and
// decisions reach the person off.
func (m *Module) SetNotifier(notifier TimeOffNotifier) {
	m.service.SetNotifier(notifier)
}
