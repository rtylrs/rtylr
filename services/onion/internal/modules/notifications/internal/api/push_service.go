package api

import (
	"context"
	"encoding/json"
	"errors"
	"net/http"

	"github.com/voxire/onion/internal/modules/notifications/internal/application"
	authPkg "github.com/voxire/onion/internal/platform/auth"
	"github.com/voxire/onion/internal/platform/logger"
	"github.com/voxire/onion/internal/platform/onekiterrors"
	"github.com/voxire/onion/internal/platform/webpush"
	hubnotificationv1 "github.com/voxire/voxie/gen/go/hub/notification/v1"
)

func (a *NotificationAPI) GetPushConfig(ctx context.Context, _ *hubnotificationv1.GetPushConfigRequest) (*hubnotificationv1.GetPushConfigResponse, error) {
	if authPkg.DeviceCtx(ctx).User == nil {
		return nil, onekiterrors.PermissionDenied()
	}
	key := a.Service.PushPublicKey()
	return &hubnotificationv1.GetPushConfigResponse{Enabled: key != "", PublicKey: key}, nil
}

func (a *NotificationAPI) RegisterPushSubscription(ctx context.Context, req *hubnotificationv1.RegisterPushSubscriptionRequest) (*hubnotificationv1.RegisterPushSubscriptionResponse, error) {
	device := authPkg.DeviceCtx(ctx)
	if device.User == nil {
		return nil, onekiterrors.PermissionDenied()
	}
	err := a.Service.SubscribePush(ctx, device.User.UserID, webpush.Subscription{
		Endpoint: req.GetEndpoint(), P256dh: req.GetP256dh(), Auth: req.GetAuth(),
	})
	switch {
	case errors.Is(err, application.ErrPushOff):
		return nil, onekiterrors.New(http.StatusConflict, "Push is not set up on this server")
	case errors.Is(err, application.ErrInvalidPreference):
		return nil, onekiterrors.New(http.StatusBadRequest, "Not a valid push subscription")
	case err != nil:
		return nil, preferenceError(ctx, err, "turn on push")
	}
	return &hubnotificationv1.RegisterPushSubscriptionResponse{Message: "Push is on for this browser"}, nil
}

func (a *NotificationAPI) RemovePushSubscription(ctx context.Context, req *hubnotificationv1.RemovePushSubscriptionRequest) (*hubnotificationv1.RemovePushSubscriptionResponse, error) {
	device := authPkg.DeviceCtx(ctx)
	if device.User == nil {
		return nil, onekiterrors.PermissionDenied()
	}
	if err := a.Service.UnsubscribePush(ctx, device.User.UserID, req.GetEndpoint()); err != nil {
		return nil, preferenceError(ctx, err, "turn off push")
	}
	return &hubnotificationv1.RemovePushSubscriptionResponse{Message: "Push is off for this browser"}, nil
}

// IssueDashWSTicket exchanges the signed-in session for a one-use ticket to
// open /dash/ws, the Portal's live channel. Browsers cannot send headers on a
// WebSocket handshake, so the socket authenticates with this instead.
func IssueDashWSTicket(w http.ResponseWriter, r *http.Request) {
	user, ok := authPkg.GetAuthUser(r.Context())
	if !ok || user == nil || user.UserID == 0 {
		http.Error(w, "unauthorized", http.StatusUnauthorized)
		return
	}
	ticket, err := authPkg.IssueWebSocketTicket(r.Context(), user)
	if err != nil {
		logger.Ctx(r.Context()).Error("dash wsbus: failed to issue websocket ticket", logger.Error(err))
		http.Error(w, "internal error", http.StatusInternalServerError)
		return
	}
	w.Header().Set("Cache-Control", "no-store")
	w.Header().Set("Pragma", "no-cache")
	w.Header().Set("Referrer-Policy", "no-referrer")
	w.Header().Set("Content-Type", "application/json")
	if err := json.NewEncoder(w).Encode(struct {
		Ticket string `json:"ticket"`
	}{Ticket: ticket}); err != nil {
		logger.Ctx(r.Context()).Warn("dash wsbus: failed to write websocket ticket", logger.Error(err))
	}
}
