package pager

import (
	"context"
	"database/sql"
	"fmt"
	"net/http"
	"testing"
	"time"

	"github.com/voxire/onion/internal/modules/pager/internal/domain"
	authPkg "github.com/voxire/onion/internal/platform/auth"
	"github.com/voxire/onion/internal/platform/authorization"
	"github.com/voxire/onion/internal/platform/tenant"
	"github.com/voxire/onion/internal/testutil"
)

func TestSettingsPermissionAcrossRolesAndBusinesses(t *testing.T) {
	db := testutil.OpenDB(t)

	// Verify the permission key is seeded on the system POS Admin role in the database
	// and load its actual permissions so this test exercises the real catalog + role grant.
	posAdminPerms := loadSystemRolePermissions(t, db, "pos", "pos.admin")
	if !containsString(posAdminPerms, "pos:pager:manage") {
		t.Fatalf("system role pos.admin permissions = %v, want pos:pager:manage", posAdminPerms)
	}

	h := newHarness(t, db)
	members := fakeScopes{
		h.a.owner.UserID:  h.a.businessID,
		h.a.member.UserID: h.a.businessID,
		h.b.owner.UserID:  h.b.businessID,
		h.b.member.UserID: h.b.businessID,
	}

	nextUID := h.a.businessID*100 + 10
	makeUser := func(businessID int64, access *authorization.EffectiveAccess) *authPkg.AuthUser {
		nextUID++
		u := &authPkg.AuthUser{
			UserID:          nextUID,
			BusinessID:      businessID,
			EffectiveAccess: access,
		}
		members[u.UserID] = businessID
		return u
	}

	// Owner without POS license (standalone Rennili venue) keeps settings access.
	standaloneOwner := makeUser(h.a.businessID, &authorization.EffectiveAccess{
		BusinessID: h.a.businessID,
		IsOwner:    true,
	})
	// Business admin keeps settings access.
	businessAdmin := makeUser(h.a.businessID, &authorization.EffectiveAccess{
		BusinessID: h.a.businessID,
		IsAdmin:    true,
	})
	// POS Admin using the permissions loaded from the database.
	posAdmin := makeUser(h.a.businessID, &authorization.EffectiveAccess{
		BusinessID: h.a.businessID,
		Apps: []authorization.EffectiveAppAccess{{
			AppID:       authorization.AppPOS,
			Licensed:    true,
			HasAccess:   true,
			Permissions: posAdminPerms,
		}},
	})
	// Custom POS role granted pos:pager:manage via the catalog in the database.
	customRoleID := seedCustomPOSRoleWithPermission(t, db, h.a.businessID, "pos:pager:manage")
	customRolePerms := loadRolePermissionsByID(t, db, customRoleID)
	customRoleUser := makeUser(h.a.businessID, &authorization.EffectiveAccess{
		BusinessID: h.a.businessID,
		Apps: []authorization.EffectiveAppAccess{{
			AppID:       authorization.AppPOS,
			Licensed:    true,
			HasAccess:   true,
			Permissions: customRolePerms,
		}},
	})
	// POS member without pos:pager:manage (e.g. cashier or location manager without the key).
	cashierWithoutKey := makeUser(h.a.businessID, &authorization.EffectiveAccess{
		BusinessID: h.a.businessID,
		Apps: []authorization.EffectiveAppAccess{{
			AppID:       authorization.AppPOS,
			Licensed:    true,
			HasAccess:   true,
			Permissions: []string{"pos:orders:view", "pos:orders:create", "pos:register:use"},
		}},
	})
	// Same person holding pos:pager:manage in business A, but acting in business B where they lack it.
	sharedUserID := nextUID + 50
	userInAWithKey := &authPkg.AuthUser{
		UserID:     sharedUserID,
		BusinessID: h.a.businessID,
		EffectiveAccess: &authorization.EffectiveAccess{
			BusinessID: h.a.businessID,
			Apps: []authorization.EffectiveAppAccess{{
				AppID:       authorization.AppPOS,
				Licensed:    true,
				HasAccess:   true,
				Permissions: []string{"pos:pager:manage"},
			}},
		},
	}
	userInBWithoutKey := &authPkg.AuthUser{
		UserID:     sharedUserID,
		BusinessID: h.b.businessID,
		EffectiveAccess: &authorization.EffectiveAccess{
			BusinessID: h.b.businessID,
			Apps: []authorization.EffectiveAppAccess{{
				AppID:       authorization.AppPOS,
				Licensed:    true,
				HasAccess:   true,
				Permissions: []string{"pos:orders:view"},
			}},
		},
	}
	t.Cleanup(tenant.SetScopeResolver(multiBusinessScopes{
		single: members,
		multi: map[int64]map[int64]bool{
			sharedUserID: {h.a.businessID: true, h.b.businessID: true},
		},
	}))

	// Owner, standalone owner, admin, POS Admin, and custom role with the key can all update settings.
	for _, tc := range []struct {
		name  string
		user  *authPkg.AuthUser
		patch string
		check func(t *testing.T, r reply)
	}{
		{
			name:  "owner",
			user:  h.a.owner,
			patch: `{"enabled":true}`,
			check: func(t *testing.T, r reply) {
				if r.body["enabled"] != true {
					t.Fatalf("enabled = %v, want true", r.body["enabled"])
				}
			},
		},
		{
			name:  "standalone owner without POS license",
			user:  standaloneOwner,
			patch: `{"label_mode":"number"}`,
			check: func(t *testing.T, r reply) {
				if r.text("label_mode") != domain.LabelModeNumber {
					t.Fatalf("label_mode = %q, want number", r.text("label_mode"))
				}
			},
		},
		{
			name:  "business admin",
			user:  businessAdmin,
			patch: `{"prep_minutes":7}`,
			check: func(t *testing.T, r reply) {
				if r.body["prep_minutes"] != float64(7) {
					t.Fatalf("prep_minutes = %v, want 7", r.body["prep_minutes"])
				}
			},
		},
		{
			name:  "POS Admin",
			user:  posAdmin,
			patch: `{"label_mode":"name"}`,
			check: func(t *testing.T, r reply) {
				if r.text("label_mode") != domain.LabelModeName {
					t.Fatalf("label_mode = %q, want name", r.text("label_mode"))
				}
			},
		},
		{
			name:  "custom role with pos:pager:manage",
			user:  customRoleUser,
			patch: `{"prep_minutes":10}`,
			check: func(t *testing.T, r reply) {
				if r.body["prep_minutes"] != float64(10) {
					t.Fatalf("prep_minutes = %v, want 10", r.body["prep_minutes"])
				}
			},
		},
	} {
		t.Run(tc.name, func(t *testing.T) {
			r := h.want(h.call(tc.user, http.MethodPut, "/pager/v1/settings", tc.patch), http.StatusOK, "")
			tc.check(t, r)
		})
	}

	// Members without the permission are refused and settings remain unchanged.
	for _, tc := range []struct {
		name string
		user *authPkg.AuthUser
	}{
		{name: "plain member", user: h.a.member},
		{name: "POS member without pos:pager:manage", user: cashierWithoutKey},
	} {
		t.Run(tc.name+" refused", func(t *testing.T) {
			if r := h.call(tc.user, http.MethodPut, "/pager/v1/settings", `{"enabled":false}`); r.status != http.StatusForbidden {
				t.Fatalf("%s update = %d %v, want 403", tc.name, r.status, r.body)
			}
			got := h.want(h.call(h.a.member, http.MethodGet, "/pager/v1/settings", ""), http.StatusOK, "")
			if got.body["enabled"] != true {
				t.Fatalf("refused update mutated enabled: %v", got.body)
			}
		})
	}

	// Two businesses: holding pos:pager:manage in business A updates only business A
	// and grants no settings access in business B.
	h.want(h.call(userInAWithKey, http.MethodPut, "/pager/v1/settings", `{"prep_minutes":12}`), http.StatusOK, "")
	if bSettings := h.want(h.call(h.b.owner, http.MethodGet, "/pager/v1/settings", ""), http.StatusOK, ""); bSettings.body["enabled"] == true || bSettings.body["prep_minutes"] == float64(12) {
		t.Fatalf("business A settings update leaked into business B: %v", bSettings.body)
	}
	if r := h.call(userInBWithoutKey, http.MethodPut, "/pager/v1/settings", `{"enabled":true}`); r.status != http.StatusForbidden {
		t.Fatalf("business A key granted access in business B: %d %v", r.status, r.body)
	}
	if bSettings := h.want(h.call(h.b.owner, http.MethodGet, "/pager/v1/settings", ""), http.StatusOK, ""); bSettings.body["enabled"] == true {
		t.Fatalf("refused cross-business update mutated business B: %v", bSettings.body)
	}
}

type multiBusinessScopes struct {
	single fakeScopes
	multi  map[int64]map[int64]bool
}

func (m multiBusinessScopes) ActiveBusinessOwner(ctx context.Context, businessID int64) (int64, error) {
	return m.single.ActiveBusinessOwner(ctx, businessID)
}

func (m multiBusinessScopes) UserBusiness(ctx context.Context, businessID, userID int64) (int64, error) {
	if allowed, ok := m.multi[userID]; ok && allowed[businessID] {
		return businessID, nil
	}
	return m.single.UserBusiness(ctx, businessID, userID)
}

func loadSystemRolePermissions(t *testing.T, db *sql.DB, appID, roleKey string) []string {
	t.Helper()
	rows, err := db.Query(`
		SELECT rp.permission_key
		FROM authorization_roles r
		JOIN authorization_role_permissions rp ON rp.role_id = r.id
		WHERE r.business_id = 0
		  AND r.app_id = ?
		  AND r.role_key = ?
		  AND r.is_system = TRUE
		ORDER BY rp.permission_key
	`, appID, roleKey)
	if err != nil {
		t.Fatalf("query system role %s/%s: %v", appID, roleKey, err)
	}
	defer rows.Close()
	var perms []string
	for rows.Next() {
		var p string
		if err := rows.Scan(&p); err != nil {
			t.Fatalf("scan permission: %v", err)
		}
		perms = append(perms, p)
	}
	return perms
}

func seedCustomPOSRoleWithPermission(t *testing.T, db *sql.DB, businessID int64, perm string) int64 {
	t.Helper()
	roleKey := fmt.Sprintf("custom.pager.%d", time.Now().UnixNano())
	res, err := db.Exec(`
		INSERT INTO authorization_roles
			(business_id, app_id, role_key, display_name, description, level, assignment_mode, is_system)
		VALUES (?, 'pos', ?, 'Cafe Pager Manager', 'Can manage Rennili board settings.', 50, 'one', FALSE)
	`, businessID, roleKey)
	if err != nil {
		t.Fatalf("insert custom role: %v", err)
	}
	roleID, err := res.LastInsertId()
	if err != nil {
		t.Fatalf("custom role id: %v", err)
	}
	t.Cleanup(func() {
		_, _ = db.Exec("DELETE FROM authorization_role_permissions WHERE role_id = ?", roleID)
		_, _ = db.Exec("DELETE FROM authorization_roles WHERE id = ?", roleID)
	})
	if _, err := db.Exec(`
		INSERT INTO authorization_role_permissions (role_id, permission_key)
		VALUES (?, ?)
	`, roleID, perm); err != nil {
		t.Fatalf("grant %s to custom role: %v", perm, err)
	}
	return roleID
}

func loadRolePermissionsByID(t *testing.T, db *sql.DB, roleID int64) []string {
	t.Helper()
	rows, err := db.Query(`
		SELECT permission_key
		FROM authorization_role_permissions
		WHERE role_id = ?
		ORDER BY permission_key
	`, roleID)
	if err != nil {
		t.Fatalf("query role %d permissions: %v", roleID, err)
	}
	defer rows.Close()
	var perms []string
	for rows.Next() {
		var p string
		if err := rows.Scan(&p); err != nil {
			t.Fatalf("scan permission: %v", err)
		}
		perms = append(perms, p)
	}
	return perms
}

func containsString(items []string, want string) bool {
	for _, item := range items {
		if item == want {
			return true
		}
	}
	return false
}
