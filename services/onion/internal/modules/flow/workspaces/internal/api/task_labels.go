package api

import (
	"context"
	"errors"
	"net/http"

	"github.com/voxire/onion/internal/modules/flow/workspaces/internal/application"
	"github.com/voxire/onion/internal/modules/flow/workspaces/internal/domain"
	"github.com/voxire/onion/internal/platform/onekiterrors"
)

// requireTaskLabels refuses a label that is not one of the business's. taskID
// is 0 for a task about to be created.
func requireTaskLabels(ctx context.Context, service *application.Service, businessID, taskID int64, labelIDs []int64) error {
	err := service.RequireTaskLabels(ctx, businessID, taskID, labelIDs)
	if errors.Is(err, domain.ErrUnauthorized) {
		return onekiterrors.New(http.StatusBadRequest, "One or more labels were not found")
	}
	if err != nil {
		return workspaceInternalError(ctx, "Check task labels failed", err)
	}
	return nil
}
