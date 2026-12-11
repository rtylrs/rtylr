package application

import (
	"context"
	"fmt"

	authPkg "github.com/voxire/onion/internal/platform/auth"
	"github.com/voxire/onion/internal/platform/authorization"
)

// AccessReader resolves what someone can do in a workspace, the same way a
// request of theirs is checked.
type AccessReader func(ctx context.Context, businessID, userID int64) (*authorization.EffectiveAccess, error)

// SetAccess lets apps address people by what they are allowed to do, such as
// everyone who can record invoice payments.
func (s *Service) SetAccess(access AccessReader) { s.access = access }

// maxAudience bounds how many people one permission lookup reads, so a very
// large workspace cannot turn one event into thousands of access checks.
const maxAudience = 500

// PeopleWithPermission lists the workspace's active people who hold permission
// in app. Owners and admins with the app hold every permission in it.
func (s *Service) PeopleWithPermission(ctx context.Context, businessID int64, app authorization.AppID, permission string) ([]int64, error) {
	if s.people == nil {
		return nil, ErrNotConfigured
	}
	people, err := s.people(ctx, businessID)
	if err != nil {
		return nil, fmt.Errorf("notifications: list people: %w", err)
	}
	ids := make([]int64, 0, len(people))
	for _, p := range people {
		if len(ids) == maxAudience {
			break
		}
		ids = append(ids, p.ID)
	}
	return s.KeepWithPermission(ctx, businessID, app, permission, ids)
}

// KeepWithPermission keeps the people among userIDs who hold permission in
// app, in the order given and without repeats. An empty permission asks only
// for access to the app. Someone whose access cannot be read is left out.
func (s *Service) KeepWithPermission(ctx context.Context, businessID int64, app authorization.AppID, permission string, userIDs []int64) ([]int64, error) {
	if s.access == nil {
		return nil, ErrNotConfigured
	}
	out := make([]int64, 0, len(userIDs))
	seen := make(map[int64]bool, len(userIDs))
	for _, id := range userIDs {
		if id <= 0 || seen[id] {
			continue
		}
		seen[id] = true
		access, err := s.access(ctx, businessID, id)
		if err != nil || access == nil {
			continue
		}
		user := &authPkg.AuthUser{UserID: id, BusinessID: businessID, EffectiveAccess: access}
		allowed := authPkg.HasAppAccess(user, app)
		if permission != "" {
			allowed = authPkg.HasAppPermission(user, app, permission)
		}
		if allowed {
			out = append(out, id)
		}
	}
	return out, nil
}
