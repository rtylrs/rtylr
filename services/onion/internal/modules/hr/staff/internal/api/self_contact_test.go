package api_test

import (
	"bytes"
	"context"
	"database/sql"
	"encoding/json"
	"fmt"
	"net/http"
	"net/http/httptest"
	"testing"
	"time"

	"github.com/voxire/onion/internal/modules/hr/staff/internal/api"
	"github.com/voxire/onion/internal/modules/hr/staff/internal/application"
	"github.com/voxire/onion/internal/modules/hr/staff/internal/infrastructure"
	authPkg "github.com/voxire/onion/internal/platform/auth"
	"github.com/voxire/onion/internal/platform/authorization"
	"github.com/voxire/onion/internal/platform/tenant"
	"github.com/voxire/onion/internal/testutil"
	hrstaffv1 "github.com/voxire/voxie/gen/go/hr/staff/v1"
)

type selfContactScopeResolver struct {
	memberships map[int64]map[int64]bool
}

func (r selfContactScopeResolver) ActiveBusinessOwner(_ context.Context, businessID int64) (int64, error) {
	return businessID, nil
}

func (r selfContactScopeResolver) UserBusiness(_ context.Context, businessID, userID int64) (int64, error) {
	if bizs, ok := r.memberships[userID]; ok && bizs[businessID] {
		return businessID, nil
	}
	return 0, fmt.Errorf("user %d not in business %d", userID, businessID)
}

func TestSelfServiceContactUpdate(t *testing.T) {
	db := testutil.OpenDB(t)
	ctx := context.Background()

	repo := infrastructure.NewRepository(db)
	svc := application.NewService(ctx, repo)
	staffAPI := api.NewStaffAPI(svc, nil)

	mux := http.NewServeMux()
	if err := hrstaffv1.RegisterStaffServiceServer(staffAPI, hrstaffv1.WithMux(mux), hrstaffv1.WithErrorWriter(api.WriteError)); err != nil {
		t.Fatalf("register staff service: %v", err)
	}

	base := time.Now().UnixMicro()
	bizA := base + 1
	bizB := base + 2
	employeeUserID := base + 101
	colleagueUserID := base + 102
	noRecordUserID := base + 103
	hrAdminUserID := base + 104

	t.Cleanup(func() {
		_, _ = db.Exec("DELETE FROM hr_staff WHERE business_id IN (?, ?)", bizA, bizB)
		_, _ = db.Exec("DELETE FROM hr_employees WHERE business_id IN (?, ?)", bizA, bizB)
	})

	// Seed employee and colleague in business A (both hr_staff and hr_employees),
	// plus another hr_staff row for employee in business B to verify tenant isolation.
	empStaffA := seedStaffAndEmployee(t, db, bizA, employeeUserID, "Nadia", "Khoury", "nadia@a.test", "Barista", 2500.00, "HR internal note A")
	colleagueStaffA := seedStaffAndEmployee(t, db, bizA, colleagueUserID, "Tarek", "Sami", "tarek@a.test", "Cashier", 2200.00, "Colleague note")
	empStaffB := seedStaffAndEmployee(t, db, bizB, employeeUserID, "Nadia", "Khoury", "nadia@b.test", "Trainer", 3100.00, "HR internal note B")

	t.Cleanup(tenant.SetScopeResolver(selfContactScopeResolver{
		memberships: map[int64]map[int64]bool{
			employeeUserID:  {bizA: true, bizB: true},
			colleagueUserID: {bizA: true},
			noRecordUserID:  {bizA: true, bizB: true},
			hrAdminUserID:   {bizA: true},
		},
	}))

	userCtx := func(userID, bizID int64, perms ...string) context.Context {
		var apps []authorization.EffectiveAppAccess
		if len(perms) > 0 {
			apps = append(apps, authorization.EffectiveAppAccess{
				AppID:       authorization.AppHR,
				Licensed:    true,
				HasAccess:   true,
				Permissions: perms,
			})
		}
		return authPkg.WithAuthUser(context.Background(), &authPkg.AuthUser{
			UserID:     userID,
			BusinessID: bizID,
			EffectiveAccess: &authorization.EffectiveAccess{
				BusinessID: bizID,
				Apps:       apps,
			},
		})
	}

	call := func(c context.Context, method, path, body string) *httptest.ResponseRecorder {
		req := httptest.NewRequest(method, path, bytes.NewBufferString(body)).WithContext(c)
		req.Header.Set("Content-Type", "application/json")
		rec := httptest.NewRecorder()
		mux.ServeHTTP(rec, req)
		return rec
	}

	// 1. Employee reads initial contact record in business A.
	getRec := call(userCtx(employeeUserID, bizA), http.MethodGet, "/hr/staff/v1/staff/me/contact", "")
	if getRec.Code != http.StatusOK {
		t.Fatalf("GET /hr/staff/v1/staff/me/contact = %d %s, want 200", getRec.Code, getRec.Body.String())
	}
	var gotInitial map[string]any
	if err := json.Unmarshal(getRec.Body.Bytes(), &gotInitial); err != nil {
		t.Fatalf("decode initial contact: %v", err)
	}
	if gotInitial["has_record"] != true {
		t.Fatalf("has_record = %v, want true", gotInitial["has_record"])
	}

	// 2. Employee updates own contact details AND tries to smuggle forbidden fields
	//    and colleague's id/user_id; only own contact fields may change.
	payload := fmt.Sprintf(`{
		"id": "%d",
		"user_id": "%d",
		"phone": "+961 70 111 222",
		"address": "Hamra Street, Bldg 12, Beirut",
		"emergency_contact_name": "Rami Khoury",
		"emergency_contact_phone": "+961 3 444 555",
		"salary": 999999,
		"hourly_rate": 500,
		"overtime_rate": 750,
		"role": "CEO",
		"department_id": "999",
		"status": "terminated",
		"notes": "Hacked note"
	}`, colleagueStaffA, colleagueUserID)

	putRec := call(userCtx(employeeUserID, bizA), http.MethodPut, "/hr/staff/v1/staff/me/contact", payload)
	if putRec.Code != http.StatusOK {
		t.Fatalf("PUT /hr/staff/v1/staff/me/contact = %d %s, want 200", putRec.Code, putRec.Body.String())
	}

	// 3. Verify HR Admin reading the staff profile sees the updated contact fields,
	//    while salary, role, status, and notes are completely unchanged.
	adminView, err := svc.GetStaffByID(ctx, bizA, empStaffA)
	if err != nil {
		t.Fatalf("GetStaffByID: %v", err)
	}
	if adminView.Phone != "+961 70 111 222" ||
		adminView.Address != "Hamra Street, Bldg 12, Beirut" ||
		adminView.EmergencyContactName != "Rami Khoury" ||
		adminView.EmergencyContactPhone != "+961 3 444 555" {
		t.Fatalf("hr_staff contact fields not updated: %+v", adminView)
	}
	if adminView.Salary != 2500.00 || adminView.Role != "Barista" || adminView.Status != "active" || adminView.Notes != "HR internal note A" {
		t.Fatalf("forbidden fields mutated on hr_staff: salary=%v role=%q status=%q notes=%q", adminView.Salary, adminView.Role, adminView.Status, adminView.Notes)
	}

	// 4. Verify hr_employees stayed in sync and its forbidden fields are untouched.
	var empPhone, empAddr, empECName, empECPhone, empStatus, empNotes string
	var empSalary float64
	if err := db.QueryRowContext(ctx, `
		SELECT COALESCE(phone,''), COALESCE(address,''), COALESCE(emergency_contact_name,''), COALESCE(emergency_contact_phone,''),
		       COALESCE(salary,0), status, COALESCE(notes,'')
		FROM hr_employees WHERE business_id = ? AND user_id = ?
	`, bizA, employeeUserID).Scan(&empPhone, &empAddr, &empECName, &empECPhone, &empSalary, &empStatus, &empNotes); err != nil {
		t.Fatalf("query hr_employees: %v", err)
	}
	if empPhone != "+961 70 111 222" || empAddr != "Hamra Street, Bldg 12, Beirut" || empECName != "Rami Khoury" || empECPhone != "+961 3 444 555" {
		t.Fatalf("hr_employees not synced: phone=%q addr=%q ec=%q/%q", empPhone, empAddr, empECName, empECPhone)
	}
	if empSalary != 2500.00 || empStatus != "active" || empNotes != "HR internal note A" {
		t.Fatalf("forbidden fields mutated on hr_employees: salary=%v status=%q notes=%q", empSalary, empStatus, empNotes)
	}

	// 5. Colleague in business A was NOT touched.
	colleague, err := svc.GetStaffByID(ctx, bizA, colleagueStaffA)
	if err != nil {
		t.Fatalf("GetStaffByID colleague: %v", err)
	}
	if colleague.Phone != "" || colleague.Address != "" || colleague.EmergencyContactName != "" {
		t.Fatalf("colleague record was modified: %+v", colleague)
	}

	// 6. Business B record for the SAME user was NOT touched.
	bizBStaff, err := svc.GetStaffByID(ctx, bizB, empStaffB)
	if err != nil {
		t.Fatalf("GetStaffByID bizB: %v", err)
	}
	if bizBStaff.Phone != "" || bizBStaff.Address != "" || bizBStaff.EmergencyContactName != "" {
		t.Fatalf("business B record was modified by business A update: %+v", bizBStaff)
	}

	// 7. User with NO HR record in business A gets has_record=false on GET and 404 on PUT.
	noRecGet := call(userCtx(noRecordUserID, bizA), http.MethodGet, "/hr/staff/v1/staff/me/contact", "")
	if noRecGet.Code != http.StatusOK {
		t.Fatalf("no-record GET = %d %s, want 200", noRecGet.Code, noRecGet.Body.String())
	}
	var noRecBody map[string]any
	if err := json.Unmarshal(noRecGet.Body.Bytes(), &noRecBody); err != nil {
		t.Fatalf("decode no-record GET: %v", err)
	}
	if noRecBody["has_record"] == true {
		t.Fatalf("no-record user got has_record=true: %v", noRecBody)
	}
	noRecPut := call(userCtx(noRecordUserID, bizA), http.MethodPut, "/hr/staff/v1/staff/me/contact", `{"phone":"+961 70 000 000","address":"","emergency_contact_name":"","emergency_contact_phone":""}`)
	if noRecPut.Code != http.StatusNotFound {
		t.Fatalf("no-record PUT = %d %s, want 404", noRecPut.Code, noRecPut.Body.String())
	}

	// 8. Saving identical values (no-op update) still succeeds with 200 OK.
	noopPut := call(userCtx(employeeUserID, bizA), http.MethodPut, "/hr/staff/v1/staff/me/contact", `{
		"phone": "+961 70 111 222",
		"address": "Hamra Street, Bldg 12, Beirut",
		"emergency_contact_name": "Rami Khoury",
		"emergency_contact_phone": "+961 3 444 555"
	}`)
	if noopPut.Code != http.StatusOK {
		t.Fatalf("no-op PUT = %d %s, want 200", noopPut.Code, noopPut.Body.String())
	}

	// 9. User with only an hr_employees row (no hr_staff row) can still read and update contact details.
	empOnlyUserID := base + 105
	t.Cleanup(tenant.SetScopeResolver(selfContactScopeResolver{
		memberships: map[int64]map[int64]bool{
			empOnlyUserID: {bizA: true},
		},
	}))
	if _, err := db.Exec(`
		INSERT INTO hr_employees (owner_id, business_id, user_id, first_name, last_name, email, employment_type, status)
		VALUES (?, ?, ?, 'Maya', 'Farah', 'maya@a.test', 'full_time', 'active')
	`, bizA, bizA, empOnlyUserID); err != nil {
		t.Fatalf("insert hr_employees-only user: %v", err)
	}
	empOnlyGet := call(userCtx(empOnlyUserID, bizA), http.MethodGet, "/hr/staff/v1/staff/me/contact", "")
	if empOnlyGet.Code != http.StatusOK {
		t.Fatalf("emp-only GET = %d %s, want 200", empOnlyGet.Code, empOnlyGet.Body.String())
	}
	var empOnlyBody map[string]any
	if err := json.Unmarshal(empOnlyGet.Body.Bytes(), &empOnlyBody); err != nil {
		t.Fatalf("decode emp-only GET: %v", err)
	}
	if empOnlyBody["has_record"] != true {
		t.Fatalf("emp-only has_record = %v, want true", empOnlyBody["has_record"])
	}
	empOnlyPut := call(userCtx(empOnlyUserID, bizA), http.MethodPut, "/hr/staff/v1/staff/me/contact", `{"phone":"+961 71 222 333","address":"Achrafieh","emergency_contact_name":"Ziad","emergency_contact_phone":"+961 3 888 999"}`)
	if empOnlyPut.Code != http.StatusOK {
		t.Fatalf("emp-only PUT = %d %s, want 200", empOnlyPut.Code, empOnlyPut.Body.String())
	}
	var savedEmpOnlyPhone string
	if err := db.QueryRowContext(ctx, "SELECT COALESCE(phone,'') FROM hr_employees WHERE business_id = ? AND user_id = ?", bizA, empOnlyUserID).Scan(&savedEmpOnlyPhone); err != nil {
		t.Fatalf("query emp-only phone: %v", err)
	}
	if savedEmpOnlyPhone != "+961 71 222 333" {
		t.Fatalf("emp-only phone = %q, want +961 71 222 333", savedEmpOnlyPhone)
	}
}

func seedStaffAndEmployee(t *testing.T, db *sql.DB, bizID, userID int64, first, last, email, role string, salary float64, notes string) int64 {
	t.Helper()
	// hr_employees has UNIQUE(user_id), so only insert into hr_employees if not already present for this user.
	var empID int64
	err := db.QueryRow("SELECT id FROM hr_employees WHERE user_id = ? LIMIT 1", userID).Scan(&empID)
	if err == sql.ErrNoRows {
		res, insertErr := db.Exec(`
			INSERT INTO hr_employees (owner_id, business_id, user_id, first_name, last_name, email, employment_type, status, salary, notes)
			VALUES (?, ?, ?, ?, ?, ?, 'full_time', 'active', ?, ?)
		`, bizID, bizID, userID, first, last, email, salary, notes)
		if insertErr != nil {
			t.Fatalf("insert hr_employees: %v", insertErr)
		}
		empID, _ = res.LastInsertId()
	} else if err != nil {
		t.Fatalf("lookup hr_employees: %v", err)
	}
	res, err := db.Exec(`
		INSERT INTO hr_staff (owner_id, business_id, user_id, employee_id, first_name, last_name, email, role, employment_type, status, salary, start_date, notes)
		VALUES (?, ?, ?, ?, ?, ?, ?, ?, 'full_time', 'active', ?, CURDATE(), ?)
	`, bizID, bizID, userID, empID, first, last, email, role, salary, notes)
	if err != nil {
		t.Fatalf("insert hr_staff: %v", err)
	}
	staffID, _ := res.LastInsertId()
	return staffID
}
