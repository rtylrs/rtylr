package api

import (
	"context"
	"errors"
	"net/http"

	"github.com/voxire/onion/internal/modules/flow/workspaces/internal/domain"
	"github.com/voxire/onion/internal/platform/logger"
	"github.com/voxire/onion/internal/platform/onekiterrors"
)

func workspaceInternalError(ctx context.Context, operation string, err error) error {
	logger.Ctx(ctx).Error(operation, logger.Error(err))
	return onekiterrors.New(http.StatusInternalServerError, "Internal server error")
}

func projectInRecycleBin() error {
	return onekiterrors.New(http.StatusConflict, "This project is in the recycle bin. Restore it first.")
}

// createTaskError answers a refused new task with its reason. Anything else is
// a fault: it goes to the log, and only fallback is shown.
func createTaskError(ctx context.Context, err error, fallback string) error {
	if errors.Is(err, domain.ErrProjectInRecycleBin) {
		return onekiterrors.New(http.StatusConflict, domain.RecycledProjectTakesNoTasks)
	}
	if isFieldInputError(err) {
		return fieldError(err, fallback)
	}
	if mapped := hierarchyError(err); mapped != nil {
		return mapped
	}
	logger.Ctx(ctx).Error("create task failed", logger.Error(err))
	return onekiterrors.New(http.StatusInternalServerError, fallback)
}

// updateTaskError is createTaskError for a change to a task that exists.
func updateTaskError(err error) error {
	if errors.Is(err, domain.ErrProjectInRecycleBin) {
		return projectInRecycleBin()
	}
	if mapped := hierarchyError(err); mapped != nil {
		return mapped
	}
	return onekiterrors.New(http.StatusInternalServerError, "Failed to update task")
}
