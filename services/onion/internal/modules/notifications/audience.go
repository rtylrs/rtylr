package notifications

import (
	"context"

	"github.com/voxire/onion/internal/modules/notifications/internal/application"
	"github.com/voxire/onion/internal/platform/authorization"
)

// AccessReader resolves what someone can do in a workspace.
type AccessReader = application.AccessReader

// WithAccess lets apps address people by permission, for example everyone who
// can record invoice payments, and check a recipient can still use an app.
func (m *Module) WithAccess(access AccessReader) *Module {
	m.service.SetAccess(access)
	return m
}

// PeopleWithPermission lists the workspace's active people who hold permission
// in app. Owners and admins with the app hold every permission in it.
func (m *Module) PeopleWithPermission(ctx context.Context, businessID int64, app authorization.AppID, permission string) ([]int64, error) {
	return m.service.PeopleWithPermission(ctx, businessID, app, permission)
}

// KeepWithPermission keeps the people among userIDs who hold permission in
// app; an empty permission asks only for access to the app.
func (m *Module) KeepWithPermission(ctx context.Context, businessID int64, app authorization.AppID, permission string, userIDs []int64) ([]int64, error) {
	return m.service.KeepWithPermission(ctx, businessID, app, permission, userIDs)
}
