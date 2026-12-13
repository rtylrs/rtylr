package api

import (
	"context"
	"errors"
	"net/http"
	"testing"

	"github.com/voxire/onion/internal/modules/hr/hr_attendance/internal/domain"
	hrcore "github.com/voxire/onion/internal/modules/hr/hr_core"
	authPkg "github.com/voxire/onion/internal/platform/auth"
	"github.com/voxire/onion/internal/platform/authorization"
	onekithttp "github.com/voxire/onion/internal/platform/onekiterrors"
	"github.com/voxire/onion/internal/platform/tenant"
	hrattendancev1 "github.com/voxire/voxie/gen/go/hr/attendance/v1"
)

type stubAttendanceService struct {
	businessID int64
	employeeID int64
	records    []domain.AttendanceRecordRecord
}

func (s *stubAttendanceService) GetMyAttendance(_ context.Context, businessID, employeeID int64, _ domain.ListAttendanceParams) ([]domain.AttendanceRecordRecord, int64, error) {
	s.businessID = businessID
	s.employeeID = employeeID
	return s.records, int64(len(s.records)), nil
}

type stubScopeResolver struct {
	businesses map[int64]int64
}

func (s stubScopeResolver) UserBusiness(_ context.Context, businessID, userID int64) (int64, error) {
	if mapped, ok := s.businesses[userID]; ok && (businessID == 0 || businessID == mapped) {
		return mapped, nil
	}
	return 0, tenant.ErrNoBusinessScope
}

func (s stubScopeResolver) ActiveBusinessOwner(_ context.Context, businessID int64) (int64, error) {
	return businessID, nil
}

type stubEmployeeLookup struct {
	byBusinessUser map[[2]int64]int64
}

func (s stubEmployeeLookup) GetEmployeeIDByUserID(_ context.Context, ownerID, userID int64) (int64, error) {
	if id, ok := s.byBusinessUser[[2]int64{ownerID, userID}]; ok {
		return id, nil
	}
	return 0, hrcore.ErrEmployeeNotFound
}

func TestGetAttendanceRequiresHRAppAccess(t *testing.T) {
	h := &GetAttendanceHandler{
		Service: &stubAttendanceService{},
		Resolve: func(context.Context) (int64, int64, error) { return 9, 7, nil },
	}
	ctx := authPkg.WithAuthUser(context.Background(), &authPkg.AuthUser{
		BusinessID: 9,
		UserID:     7,
		EffectiveAccess: &authorization.EffectiveAccess{
			Apps: []authorization.EffectiveAppAccess{{
				AppID:     authorization.AppERP,
				Licensed:  true,
				HasAccess: true,
			}},
		},
	})

	_, err := h.Serve(ctx, &GetAttendanceRequest{OwnerID: 9, EmployeeID: 7})
	var oneKitErr *onekithttp.Error
	if !errors.As(err, &oneKitErr) || oneKitErr.GetStatusCode() != http.StatusForbidden {
		t.Fatalf("want a 403 permission-denied error, got %v", err)
	}
}

func TestGetAttendanceAllowsSelfScopedHRMemberWithoutEmployeesView(t *testing.T) {
	svc := &stubAttendanceService{}
	h := &GetAttendanceHandler{
		Service: svc,
		Resolve: func(context.Context) (int64, int64, error) { return 9, 42, nil },
	}
	ctx := authPkg.WithAuthUser(context.Background(), &authPkg.AuthUser{
		BusinessID: 9,
		UserID:     7,
		EffectiveAccess: &authorization.EffectiveAccess{
			Apps: []authorization.EffectiveAppAccess{{
				AppID:     authorization.AppHR,
				Licensed:  true,
				HasAccess: true,
			}},
		},
	})

	resp, err := h.Serve(ctx, &GetAttendanceRequest{})
	if err != nil {
		t.Fatalf("expected HR member self-attendance to succeed, got %v", err)
	}
	if svc.businessID != 9 || svc.employeeID != 42 || resp.Total != 0 {
		t.Fatalf("unexpected service call business=%d employee=%d total=%d", svc.businessID, svc.employeeID, resp.Total)
	}
}

func TestGetAttendanceRejectsBusinessOverride(t *testing.T) {
	h := &GetAttendanceHandler{
		Service: &stubAttendanceService{},
		Resolve: func(context.Context) (int64, int64, error) { return 9, 7, nil },
	}
	ctx := authPkg.WithAuthUser(context.Background(), &authPkg.AuthUser{
		BusinessID: 9,
		UserID:     7,
		EffectiveAccess: &authorization.EffectiveAccess{
			Apps: []authorization.EffectiveAppAccess{{
				AppID:       authorization.AppHR,
				Licensed:    true,
				HasAccess:   true,
				Permissions: []string{"hr:employees:view"},
			}},
		},
	})

	_, err := h.Serve(ctx, &GetAttendanceRequest{OwnerID: 10, EmployeeID: 7})
	var oneKitErr *onekithttp.Error
	if !errors.As(err, &oneKitErr) || oneKitErr.GetStatusCode() != http.StatusForbidden {
		t.Fatalf("want a 403 permission-denied error, got %v", err)
	}
}

func TestResolveIdentityReturns404WhenUserHasNoEmployeeRecord(t *testing.T) {
	restore := tenant.SetScopeResolver(stubScopeResolver{
		businesses: map[int64]int64{7: 9, 8: 10},
	})
	defer restore()

	api := NewAttendanceAPI(nil, stubEmployeeLookup{
		byBusinessUser: map[[2]int64]int64{
			{10, 8}: 88,
		},
	})

	// User 7 is in business 9 with no HR employee record.
	ctxA := authPkg.WithAuthUser(context.Background(), &authPkg.AuthUser{
		BusinessID: 9,
		UserID:     7,
		EffectiveAccess: &authorization.EffectiveAccess{
			BusinessID: 9,
			IsAdmin:    true,
			Apps: []authorization.EffectiveAppAccess{{
				AppID:     authorization.AppHR,
				Licensed:  true,
				HasAccess: true,
			}},
		},
	})

	_, _, err := api.resolveIdentity(ctxA)
	if oneKitStatus(err) != http.StatusNotFound {
		t.Fatalf("status = %d (%v), want %d", oneKitStatus(err), err, http.StatusNotFound)
	}

	// Two-business check: user 8 in business 10 resolves only their own employee in business 10,
	// while user 7 in business 9 never sees business 10's employee.
	ctxB := authPkg.WithAuthUser(context.Background(), &authPkg.AuthUser{
		BusinessID: 10,
		UserID:     8,
		EffectiveAccess: &authorization.EffectiveAccess{
			BusinessID: 10,
			Apps: []authorization.EffectiveAppAccess{{
				AppID:     authorization.AppHR,
				Licensed:  true,
				HasAccess: true,
			}},
		},
	})
	bizID, empID, err := api.resolveIdentity(ctxB)
	if err != nil || bizID != 10 || empID != 88 {
		t.Fatalf("business B resolve = (%d, %d, %v), want (10, 88, nil)", bizID, empID, err)
	}
}

func TestAttendanceClockInRequestAcceptsOmittedLocationID(t *testing.T) {
	req := &hrattendancev1.AttendanceClockInRequest{Method: "app"}
	if err := req.Validate(); err != nil {
		t.Fatalf("AttendanceClockInRequest without location_id should validate, got: %v", err)
	}

	zero := int64(0)
	reqZero := &hrattendancev1.AttendanceClockInRequest{Method: "app", LocationId: &zero}
	if err := reqZero.Validate(); err != nil {
		t.Fatalf("AttendanceClockInRequest with location_id=0 should validate, got: %v", err)
	}

	neg := int64(-1)
	reqNeg := &hrattendancev1.AttendanceClockInRequest{Method: "app", LocationId: &neg}
	if err := reqNeg.Validate(); err == nil {
		t.Fatal("AttendanceClockInRequest with negative location_id must fail validation")
	}
}
