package api

import (
	"context"
	"net/http"
	"time"

	"github.com/voxire/onion/internal/platform/onekiterrors"
	hubnotificationv1 "github.com/voxire/voxie/gen/go/hub/notification/v1"
)

func parseUntil(raw string) (*time.Time, error) {
	if raw == "" {
		return nil, nil
	}
	parsed, err := time.Parse(time.RFC3339, raw)
	if err != nil {
		return nil, onekiterrors.New(http.StatusBadRequest, "until must be an RFC 3339 time")
	}
	parsed = parsed.UTC()
	return &parsed, nil
}

func (a *NotificationAPI) BulkNotifications(ctx context.Context, req *hubnotificationv1.BulkNotificationsRequest) (*hubnotificationv1.BulkNotificationsResponse, error) {
	c, err := resolveCaller(ctx)
	if err != nil {
		return nil, err
	}
	until, err := parseUntil(req.GetUntil())
	if err != nil {
		return nil, err
	}
	changed, err := a.Service.Bulk(ctx, c.businessID, c.user.UserID, req.GetAction(), req.GetIds(), until)
	if err != nil {
		return nil, preferenceError(ctx, err, "update the notifications")
	}
	return &hubnotificationv1.BulkNotificationsResponse{Changed: int32(min(changed, 200))}, nil // #nosec G115 -- at most 200 ids per request.
}

func (a *NotificationAPI) PauseNotifications(ctx context.Context, req *hubnotificationv1.PauseNotificationsRequest) (*hubnotificationv1.PauseNotificationsResponse, error) {
	c, err := resolveCaller(ctx)
	if err != nil {
		return nil, err
	}
	until, err := parseUntil(req.GetUntil())
	if err != nil {
		return nil, err
	}
	if err := a.Service.Pause(ctx, c.businessID, c.user.UserID, until); err != nil {
		return nil, preferenceError(ctx, err, "pause notifications")
	}
	resp := &hubnotificationv1.PauseNotificationsResponse{}
	if until != nil {
		resp.PausedUntil = until.Format(time.RFC3339)
	}
	return resp, nil
}
