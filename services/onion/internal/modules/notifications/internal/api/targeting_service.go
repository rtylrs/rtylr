package api

import (
	"context"

	"github.com/voxire/onion/internal/modules/notifications/internal/domain"
	hubnotificationv1 "github.com/voxire/voxie/gen/go/hub/notification/v1"
)

func toLevelPayload(l domain.ScopeLevel) *hubnotificationv1.NotificationLevel {
	return &hubnotificationv1.NotificationLevel{App: l.App, ScopeType: l.ScopeType, ScopeId: l.ScopeID, Level: l.Level}
}

func (a *NotificationAPI) ListNotificationLevels(ctx context.Context, _ *hubnotificationv1.ListNotificationLevelsRequest) (*hubnotificationv1.ListNotificationLevelsResponse, error) {
	c, err := resolveCaller(ctx)
	if err != nil {
		return nil, err
	}
	levels, err := a.Service.Levels(ctx, c.businessID, c.user.UserID)
	if err != nil {
		return nil, preferenceError(ctx, err, "load notification levels")
	}
	out := make([]*hubnotificationv1.NotificationLevel, 0, len(levels))
	for _, l := range levels {
		out = append(out, toLevelPayload(l))
	}
	return &hubnotificationv1.ListNotificationLevelsResponse{Levels: out}, nil
}

func (a *NotificationAPI) SetNotificationLevel(ctx context.Context, req *hubnotificationv1.SetNotificationLevelRequest) (*hubnotificationv1.SetNotificationLevelResponse, error) {
	c, err := resolveCaller(ctx)
	if err != nil {
		return nil, err
	}
	level := domain.ScopeLevel{App: req.GetApp(), ScopeType: req.GetScopeType(), ScopeID: req.GetScopeId(), Level: req.GetLevel()}
	if err := a.Service.SetLevel(ctx, c.businessID, c.user.UserID, level); err != nil {
		return nil, preferenceError(ctx, err, "save the notification level")
	}
	return &hubnotificationv1.SetNotificationLevelResponse{Level: toLevelPayload(level)}, nil
}

func (a *NotificationAPI) GetNotificationKeywords(ctx context.Context, _ *hubnotificationv1.GetNotificationKeywordsRequest) (*hubnotificationv1.NotificationKeywordsResponse, error) {
	c, err := resolveCaller(ctx)
	if err != nil {
		return nil, err
	}
	keywords, err := a.Service.Keywords(ctx, c.businessID, c.user.UserID)
	if err != nil {
		return nil, preferenceError(ctx, err, "load keywords")
	}
	return &hubnotificationv1.NotificationKeywordsResponse{Keywords: keywords}, nil
}

func (a *NotificationAPI) SetNotificationKeywords(ctx context.Context, req *hubnotificationv1.SetNotificationKeywordsRequest) (*hubnotificationv1.NotificationKeywordsResponse, error) {
	c, err := resolveCaller(ctx)
	if err != nil {
		return nil, err
	}
	keywords, err := a.Service.SetKeywords(ctx, c.businessID, c.user.UserID, req.GetKeywords())
	if err != nil {
		return nil, preferenceError(ctx, err, "save keywords")
	}
	return &hubnotificationv1.NotificationKeywordsResponse{Keywords: keywords}, nil
}

func (a *NotificationAPI) GetImportantPeople(ctx context.Context, _ *hubnotificationv1.GetImportantPeopleRequest) (*hubnotificationv1.ImportantPeopleResponse, error) {
	c, err := resolveCaller(ctx)
	if err != nil {
		return nil, err
	}
	people, err := a.Service.ImportantPeople(ctx, c.businessID, c.user.UserID)
	if err != nil {
		return nil, preferenceError(ctx, err, "load important people")
	}
	return a.importantPeople(ctx, c, people)
}

func (a *NotificationAPI) importantPeople(ctx context.Context, c caller, chosen []int64) (*hubnotificationv1.ImportantPeopleResponse, error) {
	choices, err := a.Service.ImportantPeopleChoices(ctx, c.businessID, c.user.UserID)
	if err != nil {
		return nil, preferenceError(ctx, err, "load people")
	}
	people := make([]*hubnotificationv1.ImportantPerson, 0, len(choices))
	for _, p := range choices {
		people = append(people, &hubnotificationv1.ImportantPerson{UserId: p.ID, Name: p.Name})
	}
	return &hubnotificationv1.ImportantPeopleResponse{UserIds: chosen, People: people}, nil
}

func (a *NotificationAPI) SetImportantPeople(ctx context.Context, req *hubnotificationv1.SetImportantPeopleRequest) (*hubnotificationv1.ImportantPeopleResponse, error) {
	c, err := resolveCaller(ctx)
	if err != nil {
		return nil, err
	}
	people, err := a.Service.SetImportantPeople(ctx, c.businessID, c.user.UserID, req.GetUserIds())
	if err != nil {
		return nil, preferenceError(ctx, err, "save important people")
	}
	return a.importantPeople(ctx, c, people)
}
