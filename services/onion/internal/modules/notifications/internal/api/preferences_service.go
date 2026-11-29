package api

import (
	"context"
	"errors"
	"net/http"
	"time"

	"github.com/voxire/onion/internal/modules/notifications/internal/application"
	"github.com/voxire/onion/internal/modules/notifications/internal/domain"
	authPkg "github.com/voxire/onion/internal/platform/auth"
	"github.com/voxire/onion/internal/platform/logger"
	"github.com/voxire/onion/internal/platform/onekiterrors"
	"github.com/voxire/onion/internal/platform/tenant"
	hubnotificationv1 "github.com/voxire/voxie/gen/go/hub/notification/v1"
)

// caller is the signed-in person and the business they are acting in.
type caller struct {
	user       *authPkg.AuthUser
	businessID int64
}

func resolveCaller(ctx context.Context) (caller, error) {
	device := authPkg.DeviceCtx(ctx)
	if device.User == nil {
		return caller{}, onekiterrors.PermissionDenied()
	}
	businessID, err := tenant.ResolveBusinessID(ctx, device.User.BusinessID, device.User.UserID)
	if err != nil {
		return caller{}, onekiterrors.PermissionDenied()
	}
	return caller{user: device.User, businessID: businessID}, nil
}

// canManageWorkspace is true for the business's owner or an admin. The
// resolved access belongs to the session's business, so a request that
// resolved to any other business is refused.
func (c caller) canManageWorkspace() bool {
	return c.businessID == c.user.BusinessID && authPkg.IsBusinessAdmin(c.user)
}

func preferenceError(ctx context.Context, err error, action string) error {
	switch {
	case errors.Is(err, application.ErrInvalidPreference):
		return onekiterrors.New(http.StatusBadRequest, err.Error())
	case errors.Is(err, application.ErrNotificationNotFound):
		return onekiterrors.New(http.StatusNotFound, "Notification not found")
	default:
		logger.Ctx(ctx).Error("notification preferences: "+action, logger.Error(err))
		return onekiterrors.New(http.StatusInternalServerError, "Failed to "+action)
	}
}

func (a *NotificationAPI) GetPreferences(ctx context.Context, _ *hubnotificationv1.GetPreferencesRequest) (*hubnotificationv1.GetPreferencesResponse, error) {
	c, err := resolveCaller(ctx)
	if err != nil {
		return nil, err
	}
	prefs, err := a.Service.GetPreferences(ctx, c.businessID, c.user.UserID)
	if err != nil {
		return nil, preferenceError(ctx, err, "load notification settings")
	}
	return &hubnotificationv1.GetPreferencesResponse{
		Preferences:        toEffective(prefs.Mine),
		Workspace:          toEffective(prefs.Workspace),
		Delivery:           toDeliveryPayload(prefs.Delivery),
		CanManageWorkspace: c.canManageWorkspace(),
	}, nil
}

func (a *NotificationAPI) UpdatePreferences(ctx context.Context, req *hubnotificationv1.UpdatePreferencesRequest) (*hubnotificationv1.UpdatePreferencesResponse, error) {
	c, err := resolveCaller(ctx)
	if err != nil {
		return nil, err
	}
	var delivery *domain.DeliverySettings
	if d := req.GetDelivery(); d != nil {
		settings, convErr := fromDeliveryPayload(d)
		if convErr != nil {
			return nil, preferenceError(ctx, convErr, "save notification settings")
		}
		delivery = &settings
	}
	if err := a.Service.SavePreferences(ctx, c.businessID, c.user.UserID, fromChoices(req.GetPreferences()), delivery); err != nil {
		return nil, preferenceError(ctx, err, "save notification settings")
	}
	return &hubnotificationv1.UpdatePreferencesResponse{Message: "Notification settings saved"}, nil
}

func (a *NotificationAPI) UpdateWorkspaceDefaults(ctx context.Context, req *hubnotificationv1.UpdateWorkspaceDefaultsRequest) (*hubnotificationv1.UpdateWorkspaceDefaultsResponse, error) {
	c, err := resolveCaller(ctx)
	if err != nil {
		return nil, err
	}
	if !c.canManageWorkspace() {
		return nil, onekiterrors.PermissionDenied()
	}
	if err := a.Service.SaveWorkspaceDefaults(ctx, c.businessID, c.user.UserID, fromChoices(req.GetPreferences())); err != nil {
		return nil, preferenceError(ctx, err, "save workspace defaults")
	}
	return &hubnotificationv1.UpdateWorkspaceDefaultsResponse{Message: "Workspace defaults saved"}, nil
}

func (a *NotificationAPI) ResetPreferences(ctx context.Context, _ *hubnotificationv1.ResetPreferencesRequest) (*hubnotificationv1.ResetPreferencesResponse, error) {
	c, err := resolveCaller(ctx)
	if err != nil {
		return nil, err
	}
	if err := a.Service.ResetPreferences(ctx, c.businessID, c.user.UserID); err != nil {
		return nil, preferenceError(ctx, err, "reset notification settings")
	}
	return &hubnotificationv1.ResetPreferencesResponse{Message: "Workspace defaults restored"}, nil
}

func (a *NotificationAPI) ListMutes(ctx context.Context, _ *hubnotificationv1.ListMutesRequest) (*hubnotificationv1.ListMutesResponse, error) {
	c, err := resolveCaller(ctx)
	if err != nil {
		return nil, err
	}
	muted, err := a.Service.ListMuted(ctx, c.businessID, c.user.UserID)
	if err != nil {
		return nil, preferenceError(ctx, err, "load muted notifications")
	}
	resp := &hubnotificationv1.ListMutesResponse{
		Mutes:   make([]*hubnotificationv1.Mute, 0, len(muted.Mutes)),
		Snoozed: make([]*hubnotificationv1.SnoozedNotification, 0, len(muted.Snoozed)),
	}
	for _, m := range muted.Mutes {
		resp.Mutes = append(resp.Mutes, &hubnotificationv1.Mute{
			App: m.App, SubjectType: m.SubjectType, SubjectId: m.SubjectID,
			SubjectTitle: m.SubjectTitle, ContextLabel: m.ContextLabel,
			CreatedAt: m.CreatedAt.UTC().Format(time.RFC3339),
		})
	}
	for _, n := range muted.Snoozed {
		item := &hubnotificationv1.SnoozedNotification{
			Id: n.ID, App: n.App, Title: n.Title, SubjectTitle: n.SubjectTitle, ContextLabel: n.ContextLabel,
		}
		if n.SnoozedUntil != nil {
			item.Until = n.SnoozedUntil.UTC().Format(time.RFC3339)
		}
		resp.Snoozed = append(resp.Snoozed, item)
	}
	return resp, nil
}

func (a *NotificationAPI) MuteNotification(ctx context.Context, req *hubnotificationv1.MuteNotificationRequest) (*hubnotificationv1.MuteNotificationResponse, error) {
	c, err := resolveCaller(ctx)
	if err != nil {
		return nil, err
	}
	if err := a.Service.MuteSubject(ctx, c.businessID, c.user.UserID, req.GetId()); err != nil {
		return nil, preferenceError(ctx, err, "mute notifications")
	}
	return &hubnotificationv1.MuteNotificationResponse{Message: "Muted"}, nil
}

func (a *NotificationAPI) RemoveMute(ctx context.Context, req *hubnotificationv1.RemoveMuteRequest) (*hubnotificationv1.RemoveMuteResponse, error) {
	c, err := resolveCaller(ctx)
	if err != nil {
		return nil, err
	}
	if err := a.Service.Unmute(ctx, c.businessID, c.user.UserID, req.GetApp(), req.GetSubjectType(), req.GetSubjectId()); err != nil {
		return nil, preferenceError(ctx, err, "unmute notifications")
	}
	return &hubnotificationv1.RemoveMuteResponse{Message: "Unmuted"}, nil
}

func (a *NotificationAPI) SnoozeNotification(ctx context.Context, req *hubnotificationv1.SnoozeNotificationRequest) (*hubnotificationv1.SnoozeNotificationResponse, error) {
	c, err := resolveCaller(ctx)
	if err != nil {
		return nil, err
	}
	var until *time.Time
	if raw := req.GetUntil(); raw != "" {
		parsed, parseErr := time.Parse(time.RFC3339, raw)
		if parseErr != nil {
			return nil, onekiterrors.New(http.StatusBadRequest, "until must be an RFC 3339 time")
		}
		parsed = parsed.UTC()
		until = &parsed
	}
	if err := a.Service.Snooze(ctx, c.businessID, c.user.UserID, req.GetId(), until, time.Now()); err != nil {
		return nil, preferenceError(ctx, err, "snooze the notification")
	}
	return &hubnotificationv1.SnoozeNotificationResponse{Message: "Snoozed"}, nil
}

func toEffective(prefs []domain.EffectivePreference) []*hubnotificationv1.EffectivePreference {
	out := make([]*hubnotificationv1.EffectivePreference, 0, len(prefs))
	for _, p := range prefs {
		out = append(out, &hubnotificationv1.EffectivePreference{
			EventType: p.EventType, Channel: p.Channel, Enabled: p.Enabled,
			Source: p.Source, WorkspaceEnabled: p.Workspace,
		})
	}
	return out
}

func fromChoices(choices []*hubnotificationv1.PreferenceChoice) []domain.Preference {
	out := make([]domain.Preference, 0, len(choices))
	for _, c := range choices {
		if c == nil {
			continue
		}
		out = append(out, domain.Preference{EventType: c.GetEventType(), Channel: c.GetChannel(), Enabled: c.GetEnabled()})
	}
	return out
}

func toDeliveryPayload(d domain.DeliverySettings) *hubnotificationv1.DeliverySettings {
	return &hubnotificationv1.DeliverySettings{
		EmailMode: d.EmailMode, DigestTime: d.DigestTime, Timezone: d.Timezone,
		QuietEnabled: d.QuietEnabled, QuietStart: d.QuietStart, QuietEnd: d.QuietEnd,
		QuietDays: int32(d.QuietDays),
	}
}

func fromDeliveryPayload(d *hubnotificationv1.DeliverySettings) (domain.DeliverySettings, error) {
	days := d.GetQuietDays()
	if days < 0 || days > 127 {
		return domain.DeliverySettings{}, application.ErrInvalidPreference
	}
	return domain.DeliverySettings{
		EmailMode: d.GetEmailMode(), DigestTime: d.GetDigestTime(), Timezone: d.GetTimezone(),
		QuietEnabled: d.GetQuietEnabled(), QuietStart: d.GetQuietStart(), QuietEnd: d.GetQuietEnd(),
		QuietDays: uint8(days), // #nosec G115 -- checked to be 0-127 above.
	}, nil
}

func (a *NotificationAPI) GetNotificationProfile(ctx context.Context, _ *hubnotificationv1.GetNotificationProfileRequest) (*hubnotificationv1.GetNotificationProfileResponse, error) {
	device := authPkg.DeviceCtx(ctx)
	if device.User == nil {
		return nil, onekiterrors.PermissionDenied()
	}
	language, err := a.Service.Language(ctx, device.User.UserID)
	if err != nil {
		return nil, preferenceError(ctx, err, "load your language")
	}
	return &hubnotificationv1.GetNotificationProfileResponse{Language: language}, nil
}

func (a *NotificationAPI) UpdateNotificationProfile(ctx context.Context, req *hubnotificationv1.UpdateNotificationProfileRequest) (*hubnotificationv1.UpdateNotificationProfileResponse, error) {
	device := authPkg.DeviceCtx(ctx)
	if device.User == nil {
		return nil, onekiterrors.PermissionDenied()
	}
	if err := a.Service.SetLanguage(ctx, device.User.UserID, req.GetLanguage()); err != nil {
		if errors.Is(err, application.ErrUnknownLanguage) {
			return nil, onekiterrors.New(http.StatusBadRequest, "language must be en, ar or fr")
		}
		return nil, preferenceError(ctx, err, "save your language")
	}
	return &hubnotificationv1.UpdateNotificationProfileResponse{Message: "Language saved"}, nil
}
