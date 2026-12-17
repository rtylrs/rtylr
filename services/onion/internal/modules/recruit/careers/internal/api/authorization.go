package api

import (
	"context"
	"net/http"

	authPkg "github.com/voxire/onion/internal/platform/auth"
	"github.com/voxire/onion/internal/platform/authorization"
	"github.com/voxire/onion/internal/platform/onekiterrors"
)

func requireRecruitPermission(ctx context.Context, permission string) (*authPkg.AuthUser, error) {
	user, ok := authPkg.GetAuthUser(ctx)
	if !ok || user == nil || !authPkg.HasAppPermission(user, authorization.AppRecruit, permission) {
		return nil, onekiterrors.PermissionDenied()
	}
	return user, nil
}

// requireJobEditor lets in people who manage postings and people who only
// create them. draftOnly is true for the second group: they change a posting
// and its questions until it is live.
func requireJobEditor(ctx context.Context) (user *authPkg.AuthUser, draftOnly bool, err error) {
	if user, err = requireRecruitPermission(ctx, "recruit:jobs:manage"); err == nil {
		return user, false, nil
	}
	user, err = requireRecruitPermission(ctx, "recruit:jobs:create")
	return user, true, err
}

func careerLiveError() error {
	return onekiterrors.New(http.StatusForbidden, "This posting is live. Ask someone who manages postings to change it.")
}
