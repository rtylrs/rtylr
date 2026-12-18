package api

import (
	"context"
	"errors"
	"net/http"

	"github.com/voxire/onion/internal/modules/hr/hr_shifts/internal/application"
	"github.com/voxire/onion/internal/modules/hr/hr_shifts/internal/domain"
	authPkg "github.com/voxire/onion/internal/platform/auth"
	"github.com/voxire/onion/internal/platform/logger"
	"github.com/voxire/onion/internal/platform/onekiterrors"
	"github.com/voxire/onion/internal/platform/tenant"
)

func GetMyScheduleRoutes() []string { return []string{"/hr/shifts/my-schedule"} }

type GetMyScheduleHandler struct{ Service *application.Service }

type GetMyScheduleRequest struct {
	WeekStart string `json:"week_start"`
}

type myScheduleShiftPayload struct {
	ID        int64  `json:"id"`
	Source    string `json:"source"`
	Date      string `json:"date"`
	StartTime string `json:"start_time"`
	EndTime   string `json:"end_time"`
	Status    string `json:"status"`
	Name      string `json:"name,omitempty"`
	Color     string `json:"color,omitempty"`
	Notes     string `json:"notes,omitempty"`
	Published bool   `json:"published"`
}

type GetMyScheduleResponse struct {
	WeekStart string                   `json:"week_start"`
	Shifts    []myScheduleShiftPayload `json:"shifts"`
}

func (h *GetMyScheduleHandler) Serve(ctx context.Context, req *GetMyScheduleRequest) (GetMyScheduleResponse, error) {
	device := authPkg.DeviceCtx(ctx)
	if device.IsAnonymous || device.User == nil {
		return GetMyScheduleResponse{}, onekiterrors.PermissionDenied()
	}

	businessID, bizErr := tenant.ResolveBusinessID(ctx, device.User.BusinessID, device.User.UserID)
	if bizErr != nil {
		return GetMyScheduleResponse{}, onekiterrors.PermissionDenied()
	}

	weekStartParam := ""
	if req != nil {
		weekStartParam = req.WeekStart
	}

	weekStart, shifts, err := h.Service.GetMySchedule(ctx, businessID, device.User.UserID, weekStartParam)
	if err != nil {
		if errors.Is(err, domain.ErrInvalidScheduleDate) {
			return GetMyScheduleResponse{}, onekiterrors.New(http.StatusBadRequest, err.Error())
		}
		logger.Ctx(ctx).Error("failed to get employee schedule", logger.Any("business_id", businessID), logger.Any("user_id", device.User.UserID), logger.Error(err))
		return GetMyScheduleResponse{}, onekiterrors.New(http.StatusInternalServerError, "Failed to get employee schedule")
	}

	payloads := make([]myScheduleShiftPayload, 0, len(shifts))
	for _, s := range shifts {
		payloads = append(payloads, myScheduleShiftPayload{
			ID:        s.ID,
			Source:    s.Source,
			Date:      s.Date,
			StartTime: s.StartTime,
			EndTime:   s.EndTime,
			Status:    s.Status,
			Name:      s.Name,
			Color:     s.Color,
			Notes:     s.Notes,
			Published: s.Published,
		})
	}

	return GetMyScheduleResponse{
		WeekStart: weekStart,
		Shifts:    payloads,
	}, nil
}
