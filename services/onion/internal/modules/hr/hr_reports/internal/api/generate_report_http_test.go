package api

import (
	"bytes"
	"context"
	"encoding/json"
	"net/http"
	"net/http/httptest"
	"testing"

	"github.com/voxire/onion/internal/modules/hr/hr_reports/internal/application"
	"github.com/voxire/onion/internal/modules/hr/hr_reports/internal/domain"
	authPkg "github.com/voxire/onion/internal/platform/auth"
	"github.com/voxire/onion/internal/platform/authorization"
	"github.com/voxire/onion/internal/platform/tenant"
)

type fakeReportRepo struct {
	rowsByBusiness map[int64][]map[string]interface{}
}

func (f *fakeReportRepo) GenerateHeadcountReport(_ context.Context, businessID int64, _ domain.ReportParams) ([]map[string]interface{}, error) {
	return f.rowsByBusiness[businessID], nil
}
func (f *fakeReportRepo) GenerateAttendanceSummaryReport(context.Context, int64, domain.ReportParams) ([]map[string]interface{}, error) {
	return nil, nil
}
func (f *fakeReportRepo) GenerateLeaveSummaryReport(context.Context, int64, domain.ReportParams) ([]map[string]interface{}, error) {
	return nil, nil
}
func (f *fakeReportRepo) GeneratePayrollSummaryReport(context.Context, int64, domain.ReportParams) ([]map[string]interface{}, error) {
	return nil, nil
}
func (f *fakeReportRepo) GenerateOvertimeSummaryReport(context.Context, int64, domain.ReportParams) ([]map[string]interface{}, error) {
	return nil, nil
}
func (f *fakeReportRepo) GenerateTimesheetSummaryReport(context.Context, int64, domain.ReportParams) ([]map[string]interface{}, error) {
	return nil, nil
}

type multiBizReportScope struct{}

func (multiBizReportScope) ActiveBusinessOwner(_ context.Context, businessID int64) (int64, error) {
	return businessID, nil
}
func (multiBizReportScope) UserBusiness(_ context.Context, businessID, _ int64) (int64, error) {
	return businessID, nil
}

type allowingViewReportsPerms struct{}

func (allowingViewReportsPerms) GetEmployeeIDByUserID(context.Context, int64, int64) (int64, error) {
	return 501, nil
}
func (allowingViewReportsPerms) HasPermission(_ context.Context, _, _ int64, key string) (bool, error) {
	return key == "view_reports", nil
}

func TestGenerateReportHandler_StructuredJSONEnvelopeRolesAndIsolation(t *testing.T) {
	restore := tenant.SetScopeResolver(multiBizReportScope{})
	t.Cleanup(restore)

	repo := &fakeReportRepo{
		rowsByBusiness: map[int64][]map[string]interface{}{
			100: {
				{
					"department":      "Cafe Ops",
					"location":        "Hamra",
					"employment_type": "full_time",
					"status":          "active",
					"employee_count":  int64(3),
				},
			},
			200: {
				{
					"department":      "Other Biz",
					"location":        "Unassigned",
					"employment_type": "full_time",
					"status":          "active",
					"employee_count":  int64(1),
				},
			},
		},
	}

	makeUserCtx := func(bizID int64, isOwner, isAdmin bool, perms ...string) context.Context {
		device := &authPkg.Device{User: &authPkg.AuthUser{
			UserID:     42,
			BusinessID: bizID,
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
		}}
		return device.Ctx(context.Background())
	}

	call := func(h *GenerateReportHandler, ctx context.Context, payload string) *httptest.ResponseRecorder {
		req := httptest.NewRequest(http.MethodPost, "/hr/reports/generate", bytes.NewBufferString(payload)).WithContext(ctx)
		rr := httptest.NewRecorder()
		h.ServeHTTP(rr, req)
		return rr
	}

	svc := application.NewService(context.Background(), repo)
	h := &GenerateReportHandler{Service: svc, Permissions: denyingReportPerms{}}

	// 1. Flat snake_case request returns structured JSON payload with columns & rows.
	hrAdminCtx := makeUserCtx(100, false, false, "hr:employees:view", "hr:employees:manage")
	rr := call(h, hrAdminCtx, `{"report_type":"headcount","date_from":"2026-11-12","date_to":"2026-12-12","format":"json"}`)
	if rr.Code != http.StatusOK {
		t.Fatalf("flat headcount status = %d (%s), want 200", rr.Code, rr.Body.String())
	}
	var resp struct {
		ReportType  string                   `json:"report_type"`
		GeneratedAt int64                    `json:"generated_at"`
		Columns     []string                 `json:"columns"`
		Rows        []map[string]interface{} `json:"rows"`
	}
	if err := json.Unmarshal(rr.Body.Bytes(), &resp); err != nil {
		t.Fatalf("decode structured JSON response (%s): %v", rr.Body.String(), err)
	}
	if resp.ReportType != "headcount" || resp.GeneratedAt <= 0 || len(resp.Rows) != 1 {
		t.Fatalf("unexpected structured response: %+v", resp)
	}
	wantCols := []string{"department", "location", "employment_type", "status", "employee_count"}
	if len(resp.Columns) != len(wantCols) {
		t.Fatalf("columns = %v, want %v", resp.Columns, wantCols)
	}
	for i, col := range wantCols {
		if resp.Columns[i] != col {
			t.Fatalf("columns[%d] = %q, want %q (all: %v)", i, resp.Columns[i], col, resp.Columns)
		}
	}
	if resp.Rows[0]["department"] != "Cafe Ops" {
		t.Fatalf("unexpected row department: %+v", resp.Rows[0])
	}

	// 2. Wrapped { "request": { ... } } envelope (used by Desktop) also works.
	rr = call(h, hrAdminCtx, `{"request":{"report_type":"headcount","date_from":"2026-11-12","date_to":"2026-12-12","format":"json"}}`)
	if rr.Code != http.StatusOK {
		t.Fatalf("wrapped headcount status = %d (%s), want 200", rr.Code, rr.Body.String())
	}

	// 3. Role matrix: Owner, Admin, HR Manager, Payroll Viewer allowed; plain employee without view_reports refused (403).
	for _, tc := range []struct {
		name string
		ctx  context.Context
		want int
	}{
		{"owner", makeUserCtx(100, true, false), http.StatusOK},
		{"admin", makeUserCtx(100, false, true), http.StatusOK},
		{"hr_manager", makeUserCtx(100, false, false, "hr:employees:manage"), http.StatusOK},
		{"payroll_viewer", makeUserCtx(100, false, false, "hr:payroll:view"), http.StatusOK},
		{"plain_employee", makeUserCtx(100, false, false, "hr:employees:view"), http.StatusForbidden},
	} {
		rec := call(h, tc.ctx, `{"report_type":"headcount","date_from":"2026-11-12","date_to":"2026-12-12","format":"json"}`)
		if rec.Code != tc.want {
			t.Fatalf("%s status = %d (%s), want %d", tc.name, rec.Code, rec.Body.String(), tc.want)
		}
	}

	// 4. Plain employee with HR-internal view_reports permission is allowed.
	hInternal := &GenerateReportHandler{Service: svc, Permissions: allowingViewReportsPerms{}}
	rr = call(hInternal, makeUserCtx(100, false, false, "hr:employees:view"), `{"report_type":"headcount","date_from":"2026-11-12","date_to":"2026-12-12","format":"json"}`)
	if rr.Code != http.StatusOK {
		t.Fatalf("employee with view_reports status = %d, want 200", rr.Code)
	}

	// 5. Two-business isolation: business 200 HR Admin only sees business 200 data.
	rr = call(h, makeUserCtx(200, false, false, "hr:employees:manage"), `{"report_type":"headcount","date_from":"2026-11-12","date_to":"2026-12-12","format":"json"}`)
	if rr.Code != http.StatusOK {
		t.Fatalf("biz 200 status = %d, want 200", rr.Code)
	}
	var biz2Resp struct {
		Rows []map[string]interface{} `json:"rows"`
	}
	if err := json.Unmarshal(rr.Body.Bytes(), &biz2Resp); err != nil {
		t.Fatalf("decode biz 200 response: %v", err)
	}
	if len(biz2Resp.Rows) != 1 || biz2Resp.Rows[0]["department"] != "Other Biz" {
		t.Fatalf("biz 200 isolation failed: %+v", biz2Resp.Rows)
	}
}
