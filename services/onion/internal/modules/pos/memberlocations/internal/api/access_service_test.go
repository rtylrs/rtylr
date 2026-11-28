package api

import (
	"context"
	"errors"
	"net/http"
	"testing"

	"github.com/voxire/onion/internal/modules/pos/memberlocations/internal/domain"
	authPkg "github.com/voxire/onion/internal/platform/auth"
	"github.com/voxire/onion/internal/platform/authorization"
	"github.com/voxire/onion/internal/platform/onekiterrors"
	"github.com/voxire/onion/internal/platform/tenant"
	posaccessv1 "github.com/voxire/voxie/gen/go/pos/access/v1"
)

type stubScopeResolver struct {
	businessID int64
	ownerID    int64
}

func (s stubScopeResolver) ActiveBusinessOwner(context.Context, int64) (int64, error) {
	return s.ownerID, nil
}
func (s stubScopeResolver) UserBusiness(context.Context, int64, int64) (int64, error) {
	return s.businessID, nil
}

func int64Ptr(v int64) *int64 { return &v }

func httpStatusOf(err error) int {
	var okErr *onekiterrors.Error
	if errors.As(err, &okErr) {
		return okErr.HTTPStatusCode()
	}
	return 0
}

type stubAccessService struct {
	locationBelongs bool
	isAssigned      bool
	roster          []domain.RosterEntry
	assignedCalls   []struct {
		businessID, userID, locationID int64
		manageUsers, manageTerm, rpts  bool
	}
	onAssign func()
}

func (s *stubAccessService) ListForUser(context.Context, int64, int64) ([]domain.MemberLocation, error) {
	return nil, nil
}
func (s *stubAccessService) GetMyLocations(context.Context, int64, int64) ([]domain.MyLocation, error) {
	return nil, nil
}
func (s *stubAccessService) GetBusinessLocations(context.Context, int64) ([]domain.MyLocation, error) {
	return nil, nil
}
func (s *stubAccessService) GetLocationRoster(context.Context, int64, int64) ([]domain.RosterEntry, error) {
	return s.roster, nil
}
func (s *stubAccessService) IsAssignedToLocation(context.Context, int64, int64, int64) (bool, error) {
	return s.isAssigned, nil
}
func (s *stubAccessService) LocationBelongsToBusiness(context.Context, int64, int64) (bool, error) {
	return s.locationBelongs, nil
}
func (s *stubAccessService) Assign(_ context.Context, businessID, userID, locationID int64, manageUsers, manageTerm, rpts bool) (int64, error) {
	s.assignedCalls = append(s.assignedCalls, struct {
		businessID, userID, locationID int64
		manageUsers, manageTerm, rpts  bool
	}{businessID, userID, locationID, manageUsers, manageTerm, rpts})
	if s.onAssign != nil {
		s.onAssign()
	}
	return 1, nil
}
func (s *stubAccessService) Remove(context.Context, int64, int64) error { return nil }

func ctxWithPOSUser(t *testing.T, userID, businessID int64, isOwner bool) context.Context {
	t.Helper()
	t.Cleanup(tenant.SetScopeResolver(stubScopeResolver{businessID: businessID, ownerID: userID}))
	access := &authorization.EffectiveAccess{
		IsOwner: isOwner,
		Apps: []authorization.EffectiveAppAccess{
			{
				AppID:     authorization.AppPOS,
				Licensed:  true,
				HasAccess: true,
			},
		},
	}
	return authPkg.WithAuthUser(context.Background(), &authPkg.AuthUser{
		UserID:          userID,
		BusinessID:      businessID,
		EffectiveAccess: access,
	})
}

func TestGetLocationRoster_ReturnsNotFoundWhenLocationBelongsToAnotherWorkspace(t *testing.T) {
	svc := &stubAccessService{locationBelongs: false}
	api := NewAccessAPI(svc)

	_, err := api.GetLocationRoster(ctxWithPOSUser(t, 10, 42, true), &posaccessv1.GetLocationRosterRequest{
		LocationId: int64Ptr(999),
	})
	if err == nil {
		t.Fatal("expected error for foreign location")
	}
	if status := httpStatusOf(err); status != http.StatusNotFound {
		t.Fatalf("status = %d, want %d (err=%v)", status, http.StatusNotFound, err)
	}
	if len(svc.assignedCalls) != 0 {
		t.Fatalf("must not auto-assign on foreign location, got %d calls", len(svc.assignedCalls))
	}
}

func TestGetLocationRoster_AutoAssignsOwnerWhenRosterIsEmpty(t *testing.T) {
	svc := &stubAccessService{locationBelongs: true, roster: nil}
	svc.onAssign = func() {
		svc.roster = []domain.RosterEntry{
			{UserID: 10, Name: "Voxire Owner", HasPIN: false, IsManager: true},
		}
	}
	api := NewAccessAPI(svc)

	resp, err := api.GetLocationRoster(ctxWithPOSUser(t, 10, 42, true), &posaccessv1.GetLocationRosterRequest{
		LocationId: int64Ptr(7),
	})
	if err != nil {
		t.Fatalf("unexpected error: %v", err)
	}
	if len(svc.assignedCalls) != 1 {
		t.Fatalf("expected 1 auto-assign call, got %d", len(svc.assignedCalls))
	}
	call := svc.assignedCalls[0]
	if call.businessID != 42 || call.userID != 10 || call.locationID != 7 || !call.manageUsers || !call.manageTerm || !call.rpts {
		t.Fatalf("unexpected assign args: %+v", call)
	}
	if len(resp.GetRoster()) != 1 || resp.GetRoster()[0].GetUserId() != 10 || !resp.GetRoster()[0].GetIsManager() {
		t.Fatalf("unexpected roster response: %+v", resp.GetRoster())
	}
}

func TestGetLocationRoster_DoesNotAutoAssignWhenStaffAlreadyAssigned(t *testing.T) {
	svc := &stubAccessService{
		locationBelongs: true,
		roster: []domain.RosterEntry{
			{UserID: 20, Name: "Cashier", HasPIN: true, IsManager: false, POSRole: "cashier"},
		},
	}
	api := NewAccessAPI(svc)

	resp, err := api.GetLocationRoster(ctxWithPOSUser(t, 10, 42, true), &posaccessv1.GetLocationRosterRequest{
		LocationId: int64Ptr(7),
	})
	if err != nil {
		t.Fatalf("unexpected error: %v", err)
	}
	if len(svc.assignedCalls) != 0 {
		t.Fatalf("expected no auto-assign when roster is non-empty, got %d", len(svc.assignedCalls))
	}
	if len(resp.GetRoster()) != 1 || resp.GetRoster()[0].GetUserId() != 20 {
		t.Fatalf("unexpected roster: %+v", resp.GetRoster())
	}
}

func TestGetLocationRoster_DeniesUnassignedNonAdminStaff(t *testing.T) {
	svc := &stubAccessService{locationBelongs: true, isAssigned: false}
	api := NewAccessAPI(svc)

	_, err := api.GetLocationRoster(ctxWithPOSUser(t, 30, 42, false), &posaccessv1.GetLocationRosterRequest{
		LocationId: int64Ptr(7),
	})
	if err == nil {
		t.Fatal("expected permission denied")
	}
	if status := httpStatusOf(err); status != http.StatusForbidden {
		t.Fatalf("status = %d, want %d (err=%v)", status, http.StatusForbidden, err)
	}
}
