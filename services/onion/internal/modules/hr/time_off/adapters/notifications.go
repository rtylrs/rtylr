// Package timeoffadapters connects HR time off to the shared notifications
// module.
package timeoffadapters

import (
	"context"
	"strings"

	"github.com/voxire/onion/internal/modules/hr/time_off"
	"github.com/voxire/onion/internal/modules/notifications"
	"github.com/voxire/onion/internal/platform/authorization"
)

const (
	hrApp              = "hr"
	timeOffSubjectType = "hr_time_off_request"
	timeOffLink        = "/hr/time-off"
	approvePermission  = "hr:time_off:approve"
)

// Time off sends the leave events, so the same settings and sentences cover
// both. The stored titles are the English fallback.
var timeOffTitles = map[string]string{
	time_off.TimeOffRequested: "Time off to approve",
	time_off.TimeOffApproved:  "Time off approved",
	time_off.TimeOffRejected:  "Time off declined",
}

type timeOffNotifier struct{ module *notifications.Module }

// NewTimeOffNotifier sends time-off notices through the shared notifications.
func NewTimeOffNotifier(module *notifications.Module) time_off.TimeOffNotifier {
	return timeOffNotifier{module: module}
}

func (a timeOffNotifier) Notify(ctx context.Context, n time_off.TimeOffNotice) error {
	title, ok := timeOffTitles[n.Event]
	if !ok || n.RequestID <= 0 {
		return nil
	}
	// Only people who can open HR are told; the rest could not act on it.
	recipients, err := a.module.KeepWithPermission(ctx, n.BusinessID, authorization.AppHR, "", n.Recipients)
	if err != nil || len(recipients) == 0 {
		return err
	}
	subject := strings.TrimSpace(n.Type)
	if subject == "" {
		subject = "Time off"
	}
	_, err = a.module.Notify(ctx, notifications.Event{
		BusinessID:   n.BusinessID,
		App:          hrApp,
		EventType:    "hr.leave." + n.Event,
		ActorID:      n.ActorID,
		SubjectType:  timeOffSubjectType,
		SubjectID:    n.RequestID,
		SubjectTitle: subject,
		Title:        title,
		Body:         body(n.StartDate, n.EndDate, n.Reason),
		Link:         timeOffLink,
		NeedsAction:  n.NeedsAction,
		Recipients:   recipients,
	})
	return err
}

func (a timeOffNotifier) Resolve(ctx context.Context, businessID, requestID int64) error {
	return a.module.ResolveSubject(ctx, notifications.Resolution{
		BusinessID:  businessID,
		App:         hrApp,
		SubjectType: timeOffSubjectType,
		SubjectID:   requestID,
	})
}

// Approvers are the people who can approve time off.
func (a timeOffNotifier) Approvers(ctx context.Context, businessID int64) ([]int64, error) {
	return a.module.PeopleWithPermission(ctx, businessID, authorization.AppHR, approvePermission)
}

// body carries the days as 2026-12-04/2026-12-06, then any reason on the next
// line, as leave does, for the reader's language to format.
func body(start, end, reason string) string {
	out := start + "/" + end
	if reason = strings.TrimSpace(reason); reason != "" {
		out += "\n" + reason
	}
	return out
}
