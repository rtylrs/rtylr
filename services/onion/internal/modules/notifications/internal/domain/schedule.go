package domain

import (
	"strconv"
	"strings"
	"time"
)

// EmailGrace is how long an instant email waits, so something seen and dealt
// with in the app never also lands in the inbox, and bursts arrive as one.
const EmailGrace = 5 * time.Minute

// clock parses "HH:MM"; a malformed value reads as midnight.
func clock(value string) (int, int) {
	parts := strings.SplitN(value, ":", 2)
	if len(parts) != 2 {
		return 0, 0
	}
	h, errH := strconv.Atoi(parts[0])
	m, errM := strconv.Atoi(parts[1])
	if errH != nil || errM != nil || h < 0 || h > 23 || m < 0 || m > 59 {
		return 0, 0
	}
	return h, m
}

// Location is the person's time zone, or UTC when it is unknown.
func (d DeliverySettings) Location() *time.Location {
	if d.Timezone == "" {
		return time.UTC
	}
	loc, err := time.LoadLocation(d.Timezone)
	if err != nil {
		return time.UTC
	}
	return loc
}

func at(day time.Time, value string) time.Time {
	h, m := clock(value)
	return time.Date(day.Year(), day.Month(), day.Day(), h, m, 0, 0, day.Location())
}

// Paused reports whether email and push are paused at t.
func (d DeliverySettings) Paused(t time.Time) bool {
	return d.PausedUntil != nil && d.PausedUntil.After(t)
}

// HoldUntil returns when email and push may go out again at t: after a pause
// and after the quiet window that covers its end. It returns t itself when
// nothing holds them.
func (d DeliverySettings) HoldUntil(t time.Time) time.Time {
	if d.Paused(t) {
		return d.QuietUntil(d.PausedUntil.UTC())
	}
	return d.QuietUntil(t)
}

// QuietUntil returns when the quiet window covering t ends, or t itself when
// t is outside quiet hours. A window belongs to the day it starts on, so
// "22:00 to 07:00, Monday to Friday" is quiet on Friday night into Saturday
// morning but not on Sunday night.
func (d DeliverySettings) QuietUntil(t time.Time) time.Time {
	if !d.QuietEnabled || d.QuietStart == d.QuietEnd {
		return t
	}
	loc := d.Location()
	local := t.In(loc)
	for _, offset := range []int{-1, 0} {
		day := local.AddDate(0, 0, offset)
		if d.QuietDays&(1<<uint(day.Weekday())) == 0 {
			continue
		}
		start := at(day, d.QuietStart)
		end := at(day, d.QuietEnd)
		if !end.After(start) {
			end = end.AddDate(0, 0, 1)
		}
		if !local.Before(start) && local.Before(end) {
			return end.UTC()
		}
	}
	return t
}

// PushGrace is how long a push waits, so something seen in an open Portal
// does not also buzz the phone.
const PushGrace = time.Minute

// PushDue is when a push for something that happened at t may go out.
func (d DeliverySettings) PushDue(t time.Time) time.Time {
	return d.HoldUntil(t.Add(PushGrace))
}

// InstantEmailDue is when an instant email for something that happened at t
// may go out: after the grace period, and not during quiet hours.
func (d DeliverySettings) InstantEmailDue(t time.Time) time.Time {
	return d.HoldUntil(t.Add(EmailGrace))
}

// DigestDue reports whether the daily summary should go out at now, and the
// slot it belongs to. It is due once now has passed today's summary time in
// the person's zone and no summary was sent at or after that time.
func (d DeliverySettings) DigestDue(now time.Time, last *time.Time) (bool, time.Time) {
	local := now.In(d.Location())
	slot := at(local, d.DigestTime)
	if local.Before(slot) {
		return false, slot.UTC()
	}
	if last != nil && !last.Before(slot) {
		return false, slot.UTC()
	}
	return true, slot.UTC()
}

// EmailRow is a stored notification as an email shows it.
type EmailRow struct {
	ID           int64
	BusinessID   int64
	UserID       int64
	App          string
	EventType    string
	Title        string
	Body         string
	ActorID      int64
	SubjectType  string
	SubjectID    int64
	SubjectTitle string
	ContextLabel string
	Link         string
	IsRead       bool
	Resolved     bool
	CreatedAt    time.Time
	// Breakthrough skips quiet hours and a pause.
	Breakthrough bool
}

// DigestTarget is a person who chose a daily summary in one business.
type DigestTarget struct {
	BusinessID int64
	UserID     int64
	Settings   DeliverySettings
	LastDigest *time.Time
}

// Unsubscribe is what a "stop emails like this" link turns off.
type Unsubscribe struct {
	BusinessID int64
	UserID     int64
	EventType  string
}

// PushSubscription is one browser or installed app a person gets pushes on.
type PushSubscription struct {
	ID       int64
	Endpoint string
	P256dh   string
	Auth     string
}
