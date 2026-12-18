package api

import (
	"context"
	"errors"
	"net/http"
	"testing"

	"github.com/voxire/onion/internal/modules/hr/hr_shifts/internal/application"
	authPkg "github.com/voxire/onion/internal/platform/auth"
	"github.com/voxire/onion/internal/platform/tenant"
)

type stubShiftScopeResolver struct{}

func (stubShiftScopeResolver) ActiveBusinessOwner(_ context.Context, businessID int64) (int64, error) {
	return businessID, nil
}

func (stubShiftScopeResolver) UserBusiness(_ context.Context, businessID, _ int64) (int64, error) {
	return businessID, nil
}

func httpStatusOf(err error) int {
	var coded interface{ HTTPStatusCode() int }
	if errors.As(err, &coded) {
		return coded.HTTPStatusCode()
	}
	return 0
}

func TestGetMyScheduleHandler_RejectsAnonymous(t *testing.T) {
	h := &GetMyScheduleHandler{Service: application.NewService(context.Background(), nil, nil, nil, nil)}
	_, err := h.Serve(context.Background(), &GetMyScheduleRequest{WeekStart: "2026-12-07"})
	if err == nil {
		t.Fatal("expected permission denied for anonymous caller")
	}
	if status := httpStatusOf(err); status != http.StatusForbidden {
		t.Fatalf("status = %d, want 403 (err=%v)", status, err)
	}
}

func TestGetMyScheduleHandler_AllowsRegularEmployeeWithoutScheduleManagePerm(t *testing.T) {
	restore := tenant.SetScopeResolver(stubShiftScopeResolver{})
	t.Cleanup(restore)

	// No permissions at all on the user: /hr/shifts/my-schedule is self-scoped
	// and must not require hr:schedules:manage.
	ctx := (&authPkg.Device{
		User: &authPkg.AuthUser{
			UserID:     501,
			BusinessID: 1001,
		},
	}).Ctx(context.Background())

	h := &GetMyScheduleHandler{Service: application.NewService(context.Background(), nil, nil, nil, nil)}
	resp, err := h.Serve(ctx, &GetMyScheduleRequest{WeekStart: "2026-12-07"})
	if err != nil {
		t.Fatalf("unexpected error for employee caller: %v", err)
	}
	if resp.WeekStart != "2026-12-07" || len(resp.Shifts) != 0 {
		t.Fatalf("unexpected response: %+v", resp)
	}
}

func TestGetMyScheduleHandler_InvalidDateReturns400(t *testing.T) {
	restore := tenant.SetScopeResolver(stubShiftScopeResolver{})
	t.Cleanup(restore)

	ctx := (&authPkg.Device{
		User: &authPkg.AuthUser{
			UserID:     501,
			BusinessID: 1001,
		},
	}).Ctx(context.Background())

	h := &GetMyScheduleHandler{Service: application.NewService(context.Background(), nil, nil, nil, nil)}
	_, err := h.Serve(ctx, &GetMyScheduleRequest{WeekStart: "bad-date"})
	if err == nil {
		t.Fatal("expected bad request error")
	}
	if status := httpStatusOf(err); status != http.StatusBadRequest {
		t.Fatalf("status = %d, want 400 (err=%v)", status, err)
	}
}
