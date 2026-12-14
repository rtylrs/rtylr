package api

import (
	"bytes"
	"context"
	"encoding/json"
	"net/http"
	"net/http/httptest"
	"testing"

	"github.com/voxire/onion/internal/modules/hr/staff/internal/application"
	"github.com/voxire/onion/internal/modules/hr/staff/internal/domain"
	authPkg "github.com/voxire/onion/internal/platform/auth"
	"github.com/voxire/onion/internal/platform/authorization"
	"github.com/voxire/onion/internal/platform/tenant"
	hrstaffv1 "github.com/voxire/voxie/gen/go/hr/staff/v1"
)

type fakeStaffRepo struct {
	rows map[int64]domain.Staff
}

func (f *fakeStaffRepo) EraseUserData(context.Context, int64) error                { return nil }
func (f *fakeStaffRepo) ClockIn(context.Context, int64, int64) error               { return nil }
func (f *fakeStaffRepo) ClockOut(context.Context, int64, int64) error              { return nil }
func (f *fakeStaffRepo) CountActiveStaff(context.Context, int64) (int, error)      { return 0, nil }
func (f *fakeStaffRepo) CountDraftPayroll(context.Context, int64) (int, error)     { return 0, nil }
func (f *fakeStaffRepo) CountOnShiftToday(context.Context, int64) (int, error)     { return 0, nil }
func (f *fakeStaffRepo) CountPendingTimeOff(context.Context, int64) (int, error)   { return 0, nil }
func (f *fakeStaffRepo) CountStaffDirectory(context.Context, int64) (int64, error) { return 0, nil }
func (f *fakeStaffRepo) CreateStaff(context.Context, domain.StaffInput) (int64, error) {
	return 0, nil
}
func (f *fakeStaffRepo) EnsureStaffForUser(context.Context, int64, int64, string) error { return nil }
func (f *fakeStaffRepo) DeleteStaffForUser(context.Context, int64, int64) error         { return nil }
func (f *fakeStaffRepo) DeleteStaff(context.Context, int64, int64) error                { return nil }
func (f *fakeStaffRepo) ListManagedUserIDs(context.Context, int64, int64) ([]int64, error) {
	return nil, nil
}
func (f *fakeStaffRepo) ListStaff(context.Context, int64, string, string, string) ([]domain.Staff, error) {
	return nil, nil
}
func (f *fakeStaffRepo) ListStaffDirectory(context.Context, int64, int64, int64) ([]domain.Staff, error) {
	return nil, nil
}

func (f *fakeStaffRepo) GetStaffByID(_ context.Context, businessID, staffID int64) (*domain.Staff, error) {
	row, ok := f.rows[staffID]
	if !ok || row.BusinessID != businessID {
		return nil, domain.ErrStaffNotFound
	}
	copyRow := row
	return &copyRow, nil
}

func (f *fakeStaffRepo) GetMyContact(_ context.Context, businessID, userID int64) (domain.SelfContact, error) {
	for _, row := range f.rows {
		if row.BusinessID == businessID && row.UserID == userID {
			return domain.SelfContact{
				HasRecord:             true,
				Phone:                 row.Phone,
				Address:               row.Address,
				EmergencyContactName:  row.EmergencyContactName,
				EmergencyContactPhone: row.EmergencyContactPhone,
			}, nil
		}
	}
	return domain.SelfContact{}, nil
}

func (f *fakeStaffRepo) UpdateMyContact(_ context.Context, businessID, userID int64, input domain.SelfContact) (domain.SelfContact, error) {
	for id, row := range f.rows {
		if row.BusinessID == businessID && row.UserID == userID {
			row.Phone = input.Phone
			row.Address = input.Address
			row.EmergencyContactName = input.EmergencyContactName
			row.EmergencyContactPhone = input.EmergencyContactPhone
			f.rows[id] = row
			input.HasRecord = true
			return input, nil
		}
	}
	return domain.SelfContact{}, domain.ErrStaffNotFound
}

func (f *fakeStaffRepo) UpdateStaff(_ context.Context, businessID int64, input domain.StaffUpdateInput) error {
	row, ok := f.rows[input.ID]
	if !ok || row.BusinessID != businessID {
		return nil
	}
	row.DepartmentID = input.DepartmentID
	row.ManagerStaffID = input.ManagerStaffID
	row.FirstName = input.FirstName
	row.LastName = input.LastName
	row.Email = input.Email
	row.Phone = input.Phone
	row.Role = input.Role
	row.EmploymentType = input.EmploymentType
	row.Status = input.Status
	row.Salary = input.Salary
	row.HourlyRate = input.HourlyRate
	row.OvertimeRate = input.OvertimeRate
	row.Address = input.Address
	row.EmergencyContactName = input.EmergencyContactName
	row.EmergencyContactPhone = input.EmergencyContactPhone
	row.Apps = input.Apps
	row.Notes = input.Notes
	row.PhotoURL = input.PhotoURL
	row.Bio = input.Bio
	f.rows[input.ID] = row
	return nil
}

type fakeScopeReader struct {
	bizByUser map[int64]int64
}

func (r fakeScopeReader) ActiveBusinessOwner(_ context.Context, businessID int64) (int64, error) {
	return businessID, nil
}

func (r fakeScopeReader) UserBusiness(_ context.Context, businessID, userID int64) (int64, error) {
	if biz, ok := r.bizByUser[userID]; ok {
		return biz, nil
	}
	return businessID, nil
}

func staffHTTPUserCtx(userID, businessID int64, isOwner, isAdmin bool, perms ...string) context.Context {
	return authPkg.WithAuthUser(context.Background(), &authPkg.AuthUser{
		UserID:     userID,
		BusinessID: businessID,
		EffectiveAccess: &authorization.EffectiveAccess{
			IsOwner: isOwner,
			IsAdmin: isAdmin,
			Apps: []authorization.EffectiveAppAccess{{
				AppID:       authorization.AppHR,
				Licensed:    true,
				HasAccess:   true,
				Permissions: perms,
			}},
		},
	})
}

func TestUpdateStaffHTTP_RolesDepartmentZeroSensitivePreservationAndIsolation(t *testing.T) {
	restore := tenant.SetScopeResolver(fakeScopeReader{bizByUser: map[int64]int64{
		10: 100,
		11: 100,
		12: 100,
		13: 100,
		20: 200,
		99: 100,
	}})
	t.Cleanup(restore)

	repo := &fakeStaffRepo{
		rows: map[int64]domain.Staff{
			14: {
				ID:                    14,
				BusinessID:            100,
				UserID:                99,
				DepartmentID:          0,
				FirstName:             "Nadia",
				LastName:              "Haddad",
				Email:                 "nadia@example.com",
				Phone:                 "+961 3 000 001",
				Role:                  "Barista",
				EmploymentType:        "full_time",
				Status:                "active",
				Salary:                2400,
				HourlyRate:            15,
				OvertimeRate:          22.5,
				Address:               "Hamra Street, Beirut",
				EmergencyContactName:  "Karim Haddad",
				EmergencyContactPhone: "+961 3 000 002",
				Notes:                 "Confidential HR note",
				Bio:                   "Morning shift lead",
			},
		},
	}

	svc := application.NewService(context.Background(), repo)
	mux := http.NewServeMux()
	if err := hrstaffv1.RegisterStaffServiceServer(
		NewStaffAPI(svc, fakeStaffPermissionProvider{directoryEnabled: true}),
		hrstaffv1.WithMux(mux),
	); err != nil {
		t.Fatalf("register staff service: %v", err)
	}

	putStaff := func(ctx context.Context, path string, body map[string]any) *httptest.ResponseRecorder {
		raw, err := json.Marshal(body)
		if err != nil {
			t.Fatalf("marshal body: %v", err)
		}
		req := httptest.NewRequest(http.MethodPut, path, bytes.NewReader(raw)).WithContext(ctx)
		req.Header.Set("Content-Type", "application/json")
		rec := httptest.NewRecorder()
		mux.ServeHTTP(rec, req)
		return rec
	}

	// 1. Plain employee without hr:employees:manage is refused (403).
	memberCtx := staffHTTPUserCtx(13, 100, false, false, "hr:employees:view")
	rec := putStaff(memberCtx, "/hr/staff/v1/staff/14", map[string]any{
		"department_id":   "0",
		"first_name":      "Nadia",
		"last_name":       "Haddad",
		"email":           "nadia@example.com",
		"role":            "Shift Lead",
		"employment_type": "full_time",
		"status":          "active",
	})
	if rec.Code != http.StatusForbidden {
		t.Fatalf("plain employee update status = %d (%s), want 403", rec.Code, rec.Body.String())
	}

	// 2. HR Manager (hr:employees:manage, no sensitive_view) can update a staff
	// member with department_id=0 and must NOT wipe hidden sensitive fields.
	managerCtx := staffHTTPUserCtx(12, 100, false, false, "hr:employees:view", "hr:employees:manage")
	rec = putStaff(managerCtx, "/hr/staff/v1/staff/14", map[string]any{
		"department_id":           "0",
		"manager_staff_id":        "0",
		"first_name":              "Nadia",
		"last_name":               "Haddad",
		"email":                   "nadia@example.com",
		"phone":                   "+961 3 555 555",
		"role":                    "Senior Barista",
		"employment_type":         "full_time",
		"status":                  "active",
		"salary":                  0,
		"hourly_rate":             0,
		"overtime_rate":           0,
		"address":                 "",
		"emergency_contact_name":  "",
		"emergency_contact_phone": "",
		"notes":                   "",
		"bio":                     "Updated bio",
	})
	if rec.Code != http.StatusOK {
		t.Fatalf("HR manager update status = %d (%s), want 200", rec.Code, rec.Body.String())
	}
	afterManager := repo.rows[14]
	if afterManager.Role != "Senior Barista" || afterManager.Phone != "+961 3 555 555" || afterManager.Bio != "Updated bio" {
		t.Fatalf("HR manager non-sensitive changes not saved: %+v", afterManager)
	}
	if afterManager.Salary != 2400 || afterManager.Address != "Hamra Street, Beirut" || afterManager.EmergencyContactName != "Karim Haddad" || afterManager.Notes != "Confidential HR note" {
		t.Fatalf("HR manager update wiped sensitive fields: %+v", afterManager)
	}

	// 2b. HR Manager editing their own record still cannot modify their own
	// compensation or HR notes without sensitive/payroll permission.
	selfManagerCtx := staffHTTPUserCtx(99, 100, false, false, "hr:employees:view", "hr:employees:manage")
	rec = putStaff(selfManagerCtx, "/hr/staff/v1/staff/14", map[string]any{
		"department_id":   "0",
		"first_name":      "Nadia",
		"last_name":       "Haddad",
		"email":           "nadia@example.com",
		"role":            "Senior Barista",
		"employment_type": "full_time",
		"status":          "active",
		"salary":          99999,
		"notes":           "Self-approved raise",
	})
	if rec.Code != http.StatusOK {
		t.Fatalf("self HR manager update status = %d (%s), want 200", rec.Code, rec.Body.String())
	}
	if repo.rows[14].Salary != 2400 || repo.rows[14].Notes != "Confidential HR note" {
		t.Fatalf("self HR manager modified own compensation/notes: %+v", repo.rows[14])
	}

	// 3. HR Admin (with hr:employees:sensitive_view) can update both regular and sensitive fields.
	hrAdminCtx := staffHTTPUserCtx(11, 100, false, false, "hr:employees:view", "hr:employees:manage", "hr:employees:sensitive_view")
	rec = putStaff(hrAdminCtx, "/hr/staff/v1/staff/14", map[string]any{
		"department_id":           "5",
		"manager_staff_id":        "0",
		"first_name":              "Nadia",
		"last_name":               "Haddad",
		"email":                   "nadia@example.com",
		"phone":                   "+961 3 555 555",
		"role":                    "Cafe Lead",
		"employment_type":         "full_time",
		"status":                  "active",
		"salary":                  2800,
		"hourly_rate":             18,
		"overtime_rate":           27,
		"address":                 "Mar Mikhael, Beirut",
		"emergency_contact_name":  "Sami Haddad",
		"emergency_contact_phone": "+961 3 999 000",
		"notes":                   "Promoted",
		"bio":                     "Lead barista",
	})
	if rec.Code != http.StatusOK {
		t.Fatalf("HR admin update status = %d (%s), want 200", rec.Code, rec.Body.String())
	}
	afterAdmin := repo.rows[14]
	if afterAdmin.DepartmentID != 5 || afterAdmin.Salary != 2800 || afterAdmin.Address != "Mar Mikhael, Beirut" || afterAdmin.Notes != "Promoted" {
		t.Fatalf("HR admin update not saved: %+v", afterAdmin)
	}

	// 4. Business owner can update.
	ownerCtx := staffHTTPUserCtx(10, 100, true, false)
	rec = putStaff(ownerCtx, "/hr/staff/v1/staff/14", map[string]any{
		"department_id":   "5",
		"first_name":      "Nadia",
		"last_name":       "Haddad",
		"email":           "nadia@example.com",
		"role":            "Store Manager",
		"employment_type": "full_time",
		"status":          "active",
		"salary":          3000,
	})
	if rec.Code != http.StatusOK {
		t.Fatalf("owner update status = %d (%s), want 200", rec.Code, rec.Body.String())
	}

	// 5. Cross-business isolation: business 200 owner gets 404 when trying to update business 100's staff 14.
	otherBizCtx := staffHTTPUserCtx(20, 200, true, false)
	rec = putStaff(otherBizCtx, "/hr/staff/v1/staff/14", map[string]any{
		"department_id":   "0",
		"first_name":      "Hacked",
		"last_name":       "User",
		"email":           "hacked@example.com",
		"role":            "Admin",
		"employment_type": "full_time",
		"status":          "active",
	})
	if rec.Code != http.StatusNotFound {
		t.Fatalf("cross-business update status = %d (%s), want 404", rec.Code, rec.Body.String())
	}
	if repo.rows[14].FirstName != "Nadia" {
		t.Fatalf("cross-business update modified target business row: %+v", repo.rows[14])
	}
}
