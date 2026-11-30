// Package leaveadapters connects leave to the shared notifications module.
package leaveadapters

import (
	"context"
	"strings"

	"github.com/voxire/onion/internal/modules/hr/hr_leave"
	"github.com/voxire/onion/internal/modules/notifications"
	"github.com/voxire/onion/internal/platform/authorization"
)

const (
	hrApp            = "hr"
	leaveSubjectType = "hr_leave_request"
	leaveLink        = "/hr/leave"
)

// The stored titles are the English fallback; the Portal and emails write the
// sentence in the reader's language from the event type.
var leaveTitles = map[string]string{
	hr_leave.LeaveRequested: "Leave request to approve",
	hr_leave.LeaveApproved:  "Leave approved",
	hr_leave.LeaveRejected:  "Leave declined",
}

type leaveNotifier struct{ module *notifications.Module }

// NewLeaveNotifier sends leave notices through the shared notifications.
func NewLeaveNotifier(module *notifications.Module) hr_leave.LeaveNotifier {
	return leaveNotifier{module: module}
}

func (a leaveNotifier) Notify(ctx context.Context, n hr_leave.LeaveNotice) error {
	title, ok := leaveTitles[n.Event]
	if !ok || n.RequestID <= 0 {
		return nil
	}
	// Only people who can open HR are told; the rest could not act on it.
	recipients, err := a.module.KeepWithPermission(ctx, n.BusinessID, authorization.AppHR, "", n.Recipients)
	if err != nil || len(recipients) == 0 {
		return err
	}
	subject := strings.TrimSpace(n.LeaveType)
	if subject == "" {
		subject = "Leave"
	}
	_, err = a.module.Notify(ctx, notifications.Event{
		BusinessID:   n.BusinessID,
		App:          hrApp,
		EventType:    "hr.leave." + n.Event,
		ActorID:      n.ActorID,
		SubjectType:  leaveSubjectType,
		SubjectID:    n.RequestID,
		SubjectTitle: subject,
		Title:        title,
		Body:         LeaveBody(n.StartDate, n.EndDate, n.Reason),
		Link:         leaveLink,
		NeedsAction:  n.NeedsAction,
		Recipients:   recipients,
	})
	return err
}

func (a leaveNotifier) Resolve(ctx context.Context, businessID, requestID int64) error {
	return a.module.ResolveSubject(ctx, notifications.Resolution{
		BusinessID:  businessID,
		App:         hrApp,
		SubjectType: leaveSubjectType,
		SubjectID:   requestID,
	})
}

// LeaveBody carries the leave's days as 2026-12-04/2026-12-06 for the reader's
// language to format, then any reason on the next line.
func LeaveBody(start, end, reason string) string {
	body := start + "/" + end
	if reason = strings.TrimSpace(reason); reason != "" {
		body += "\n" + reason
	}
	return body
}
