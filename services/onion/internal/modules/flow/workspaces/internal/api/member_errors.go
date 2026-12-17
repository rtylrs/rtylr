package api

import (
	"errors"
	"net/http"

	"github.com/voxire/onion/internal/modules/flow/workspaces/internal/domain"
	"github.com/voxire/onion/internal/platform/onekiterrors"
)

// memberError turns a member change that was refused into its HTTP answer.
func memberError(err error, fallback string) error {
	switch {
	case errors.Is(err, domain.ErrUnauthorized):
		return onekiterrors.PermissionDenied()
	case errors.Is(err, domain.ErrMemberNotFound):
		return onekiterrors.New(http.StatusNotFound, "That person is not a member")
	case errors.Is(err, domain.ErrNotInBusiness):
		return onekiterrors.New(http.StatusNotFound, "No such person in this business")
	}
	return onekiterrors.New(http.StatusInternalServerError, fallback)
}
