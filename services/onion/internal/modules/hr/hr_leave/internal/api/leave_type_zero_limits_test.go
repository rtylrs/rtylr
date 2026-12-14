package api

import (
	"bytes"
	"context"
	"encoding/json"
	"net/http"
	"net/http/httptest"
	"testing"

	"github.com/voxire/onion/internal/modules/hr/hr_leave/internal/application"
	"github.com/voxire/onion/internal/modules/hr/hr_leave/internal/domain"
	authPkg "github.com/voxire/onion/internal/platform/auth"
	"github.com/voxire/onion/internal/platform/authorization"
	"github.com/voxire/onion/internal/platform/tenant"
	hrleavev1 "github.com/voxire/voxie/gen/go/hr/leave/v1"
)

type leaveTypeMemoryRepo struct {
	nextID int64
	byBiz  map[int64]map[int64]domain.LeaveTypeRecord
}

func newLeaveTypeMemoryRepo() *leaveTypeMemoryRepo {
	return &leaveTypeMemoryRepo{
		nextID: 1,
		byBiz:  map[int64]map[int64]domain.LeaveTypeRecord{},
	}
}

func (r *leaveTypeMemoryRepo) CreateLeaveType(_ context.Context, businessID int64, lt domain.LeaveTypeRecord) (*domain.LeaveTypeRecord, error) {
	if r.byBiz[businessID] == nil {
		r.byBiz[businessID] = map[int64]domain.LeaveTypeRecord{}
	}
	lt.ID = r.nextID
	lt.OwnerID = businessID
	r.nextID++
	r.byBiz[businessID][lt.ID] = lt
	cp := lt
	return &cp, nil
}

func (r *leaveTypeMemoryRepo) ListLeaveTypes(_ context.Context, businessID int64, _ domain.ListLeaveTypesParams) ([]domain.LeaveTypeRecord, int64, error) {
	out := []domain.LeaveTypeRecord{}
	for _, lt := range r.byBiz[businessID] {
		out = append(out, lt)
	}
	return out, int64(len(out)), nil
}

func (r *leaveTypeMemoryRepo) GetLeaveType(_ context.Context, businessID, id int64) (*domain.LeaveTypeRecord, error) {
	lt, ok := r.byBiz[businessID][id]
	if !ok {
		return nil, domain.ErrLeaveTypeNotFound
	}
	cp := lt
	return &cp, nil
}

func (r *leaveTypeMemoryRepo) UpdateLeaveType(_ context.Context, businessID int64, lt domain.LeaveTypeRecord) error {
	if _, ok := r.byBiz[businessID][lt.ID]; !ok {
		return domain.ErrLeaveTypeNotFound
	}
	r.byBiz[businessID][lt.ID] = lt
	return nil
}

func (r *leaveTypeMemoryRepo) UpdateLeaveTypePatch(_ context.Context, businessID, id int64, patch domain.LeaveTypePatch) error {
	cur, ok := r.byBiz[businessID][id]
	if !ok {
		return domain.ErrLeaveTypeNotFound
	}
	updated := domain.ApplyLeaveTypePatch(cur, patch)
	r.byBiz[businessID][id] = updated
	return nil
}

func (r *leaveTypeMemoryRepo) AddToEntitledDays(context.Context, int64, int64, int64, int32, float64, int32) error {
	return nil
}
func (r *leaveTypeMemoryRepo) AdvanceLeaveApprovalLevel(context.Context, int64, int64, int32) error {
	return nil
}
func (r *leaveTypeMemoryRepo) ApplyYearEndCarryover(context.Context, int64, int32, int32) error {
	return nil
}
func (r *leaveTypeMemoryRepo) ApproveLeaveRequestWithAllocations(context.Context, int64, int64, int64, int64, []domain.LeaveDayAllocation) error {
	return nil
}
func (r *leaveTypeMemoryRepo) CancelLeaveRequestWithBalance(context.Context, int64, int64, int64, int64, []domain.LeaveDayAllocation) error {
	return nil
}
func (r *leaveTypeMemoryRepo) CountLeaveBalances(context.Context, int64, int64, int32) (int64, error) {
	return 0, nil
}
func (r *leaveTypeMemoryRepo) CreateLeaveRequestWithBalance(context.Context, int64, domain.LeaveRequestRecord, []domain.LeaveDayAllocation, []domain.FutureYearSeed) (*domain.LeaveRequestRecord, error) {
	return nil, nil
}
func (r *leaveTypeMemoryRepo) GetLeaveRequest(context.Context, int64, int64) (*domain.LeaveRequestRecord, error) {
	return nil, nil
}
func (r *leaveTypeMemoryRepo) ListAllActiveLeaveTypesForOwner(context.Context, int64) ([]domain.LeaveTypeRecord, error) {
	return nil, nil
}
func (r *leaveTypeMemoryRepo) ListBalancesForAccrual(context.Context, int64, int32, int32) ([]domain.LeaveBalanceRecord, error) {
	return nil, nil
}
func (r *leaveTypeMemoryRepo) ListDistinctOwnerIDs(context.Context) ([]int64, error) {
	return nil, nil
}
func (r *leaveTypeMemoryRepo) ListLeaveBalances(context.Context, int64, int64, int32) ([]domain.LeaveBalanceRecord, error) {
	return nil, nil
}
func (r *leaveTypeMemoryRepo) ListLeaveCalendar(context.Context, int64, int64, string, string) ([]domain.LeaveRequestRecord, error) {
	return nil, nil
}
func (r *leaveTypeMemoryRepo) ListLeaveRequests(context.Context, int64, domain.ListLeaveRequestsParams) ([]domain.LeaveRequestRecord, int64, error) {
	return nil, 0, nil
}
func (r *leaveTypeMemoryRepo) SeedMissingLeaveBalances(context.Context, int64, int64, int32) (int64, error) {
	return 0, nil
}
func (r *leaveTypeMemoryRepo) RejectLeaveRequestWithBalance(context.Context, int64, int64, int64, int64, []domain.LeaveDayAllocation, string) error {
	return nil
}

type leaveTestScopeResolver struct {
	businesses map[int64]int64
}

func (s leaveTestScopeResolver) ActiveBusinessOwner(_ context.Context, businessID int64) (int64, error) {
	return businessID, nil
}

func (s leaveTestScopeResolver) UserBusiness(_ context.Context, businessID, userID int64) (int64, error) {
	if mapped, ok := s.businesses[userID]; ok && (businessID == 0 || businessID == mapped) {
		return mapped, nil
	}
	return 0, tenant.ErrNoBusinessScope
}

func leaveCallerContext(businessID, userID int64, owner, admin bool, perms ...string) context.Context {
	return authPkg.WithAuthUser(context.Background(), &authPkg.AuthUser{
		BusinessID: businessID,
		UserID:     userID,
		EffectiveAccess: &authorization.EffectiveAccess{
			BusinessID: businessID,
			IsOwner:    owner,
			IsAdmin:    admin,
			Apps: []authorization.EffectiveAppAccess{{
				AppID:       authorization.AppHR,
				Licensed:    true,
				HasAccess:   true,
				Permissions: perms,
			}},
		},
	})
}

func TestLeaveTypeContractAcceptsZeroCarryoverAndNoticeDays(t *testing.T) {
	zero := int32(0)
	neg := int32(-1)
	amount := float64(15)

	createZero := &hrleavev1.CreateLeaveTypeRequest{
		Name:             "Sick Leave",
		IsPaid:           true,
		RequiresApproval: true,
		AccrualAmount:    &amount,
		MaxCarryoverDays: &zero,
		MinNoticeDays:    &zero,
	}
	if err := createZero.Validate(); err != nil {
		t.Fatalf("CreateLeaveTypeRequest with 0 carryover and 0 notice must validate, got: %v", err)
	}

	createNeg := &hrleavev1.CreateLeaveTypeRequest{
		Name:             "Sick Leave",
		MaxCarryoverDays: &neg,
		MinNoticeDays:    &zero,
	}
	if err := createNeg.Validate(); err == nil {
		t.Fatal("CreateLeaveTypeRequest with negative max_carryover_days must fail validation")
	}

	updateZero := &hrleavev1.UpdateLeaveTypeBody{
		MaxCarryoverDays: &zero,
		MinNoticeDays:    &zero,
	}
	if err := updateZero.Validate(); err != nil {
		t.Fatalf("UpdateLeaveTypeBody with 0 carryover and 0 notice must validate, got: %v", err)
	}

	updateNeg := &hrleavev1.UpdateLeaveTypeBody{
		MinNoticeDays: &neg,
	}
	if err := updateNeg.Validate(); err == nil {
		t.Fatal("UpdateLeaveTypeBody with negative min_notice_days must fail validation")
	}
}

func TestLeaveTypeHTTPRoundTripWithZeroLimitsAndTenantIsolation(t *testing.T) {
	restore := tenant.SetScopeResolver(leaveTestScopeResolver{
		businesses: map[int64]int64{101: 1, 102: 1, 201: 2},
	})
	defer restore()

	repo := newLeaveTypeMemoryRepo()
	svc := application.NewService(context.Background(), repo, nil, nil)
	mux := http.NewServeMux()
	if err := hrleavev1.RegisterLeaveServiceServer(NewLeaveService(svc), hrleavev1.WithMux(mux)); err != nil {
		t.Fatalf("register leave service: %v", err)
	}

	// Plain member without hr:time_off:approve is refused 403.
	createPayload := `{"name":"Sick Leave","is_paid":true,"requires_approval":true,"accrual_rule":"annual","accrual_amount":10,"max_carryover_days":0,"min_notice_days":0}`
	memberReq := httptest.NewRequest(http.MethodPost, "/hr/leave/v1/types", bytes.NewBufferString(createPayload))
	memberReq = memberReq.WithContext(leaveCallerContext(1, 102, false, false, "hr:employees:view"))
	memberRec := httptest.NewRecorder()
	mux.ServeHTTP(memberRec, memberReq)
	if memberRec.Code != http.StatusForbidden {
		t.Fatalf("plain member create status = %d, want 403", memberRec.Code)
	}

	// Approver creates a leave type with 0 carry-over and 0 notice days.
	createReq := httptest.NewRequest(http.MethodPost, "/hr/leave/v1/types", bytes.NewBufferString(createPayload))
	createReq = createReq.WithContext(leaveCallerContext(1, 101, false, false, "hr:time_off:approve"))
	createRec := httptest.NewRecorder()
	mux.ServeHTTP(createRec, createReq)
	if createRec.Code != http.StatusOK {
		t.Fatalf("create with 0 limits status = %d, body = %s", createRec.Code, createRec.Body.String())
	}

	var created struct {
		LeaveType struct {
			ID               string `json:"id"`
			MaxCarryoverDays int32  `json:"max_carryover_days"`
			MinNoticeDays    int32  `json:"min_notice_days"`
		} `json:"leave_type"`
	}
	if err := json.Unmarshal(createRec.Body.Bytes(), &created); err != nil {
		t.Fatalf("decode create response: %v", err)
	}
	if created.LeaveType.ID == "" || created.LeaveType.MaxCarryoverDays != 0 || created.LeaveType.MinNoticeDays != 0 {
		t.Fatalf("unexpected created leave type: %+v", created.LeaveType)
	}

	// Update to positive values, then update back to 0.
	for _, body := range []string{
		`{"max_carryover_days":5,"min_notice_days":3}`,
		`{"max_carryover_days":0,"min_notice_days":0}`,
	} {
		updReq := httptest.NewRequest(http.MethodPut, "/hr/leave/v1/types/"+created.LeaveType.ID, bytes.NewBufferString(body))
		updReq = updReq.WithContext(leaveCallerContext(1, 101, true, false))
		updRec := httptest.NewRecorder()
		mux.ServeHTTP(updRec, updReq)
		if updRec.Code != http.StatusOK {
			t.Fatalf("update %s status = %d, body = %s", body, updRec.Code, updRec.Body.String())
		}
	}
	got, err := repo.GetLeaveType(context.Background(), 1, 1)
	if err != nil || got.MaxCarryoverDays != 0 || got.MinNoticeDays != 0 {
		t.Fatalf("after reset to 0 got = %+v, err = %v", got, err)
	}

	// Business 2 cannot update Business 1's leave type (404).
	otherBizReq := httptest.NewRequest(http.MethodPut, "/hr/leave/v1/types/"+created.LeaveType.ID, bytes.NewBufferString(`{"max_carryover_days":0}`))
	otherBizReq = otherBizReq.WithContext(leaveCallerContext(2, 201, true, false))
	otherBizRec := httptest.NewRecorder()
	mux.ServeHTTP(otherBizRec, otherBizReq)
	if otherBizRec.Code != http.StatusNotFound {
		t.Fatalf("cross-business update status = %d, want 404", otherBizRec.Code)
	}
}
