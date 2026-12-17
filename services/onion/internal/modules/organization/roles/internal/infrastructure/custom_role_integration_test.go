package infrastructure_test

import (
	"context"
	"fmt"
	"slices"
	"testing"
	"time"

	"github.com/voxire/onion/internal/modules/organization/roles/internal/domain"
	"github.com/voxire/onion/internal/modules/organization/roles/internal/infrastructure"
	"github.com/voxire/onion/internal/testutil"
)

// A business makes a role and changes it on a connection like the API's, where
// the driver writes bytes as a binary string and MySQL 8 takes no binary in a
// JSON column. The role then counts the people who hold it: a group counts as
// everyone in it, and someone who holds the role twice counts once.
func TestCustomRoleIsSavedAndCountsPeople(t *testing.T) {
	db := testutil.OpenDBLikeAPI(t)
	ctx := context.Background()
	repo := infrastructure.NewRepository(db)
	suffix := time.Now().UnixNano()

	name := fmt.Sprintf("Shift lead %d", suffix)
	role, err := repo.CreateNormalized(ctx, testutil.OwnerID, testutil.OwnerID, domain.CreateRoleInput{
		Name: name, AppID: "erp", ScopeRules: []string{"location:1"}, Permissions: []string{"erp:inventory:view"},
	})
	if err != nil {
		t.Fatalf("create role: %v", err)
	}
	t.Cleanup(func() {
		for _, q := range []string{
			`DELETE FROM authorization_role_assignments WHERE role_id = ?`,
			`DELETE FROM authorization_audit_events WHERE role_id = ?`,
			`DELETE FROM authorization_role_permissions WHERE role_id = ?`,
			`DELETE FROM authorization_roles WHERE id = ?`,
		} {
			if _, err := db.ExecContext(ctx, q, role.ID); err != nil {
				t.Errorf("cleanup: %v", err)
			}
		}
	})
	if !slices.Equal(role.ScopeRules, []string{"location:1"}) {
		t.Errorf("scope rules after create = %v", role.ScopeRules)
	}

	role, err = repo.UpdateNormalized(ctx, testutil.OwnerID, testutil.OwnerID, domain.UpdateRoleInput{
		ID: role.ID, Name: name, ScopeRules: []string{"location:2"}, Permissions: []string{"erp:inventory:view"},
	})
	if err != nil {
		t.Fatalf("update role: %v", err)
	}
	if !slices.Equal(role.ScopeRules, []string{"location:2"}) || role.MemberCount != 0 {
		t.Errorf("after update: scope rules %v, %d people", role.ScopeRules, role.MemberCount)
	}

	insert := func(query string, args ...any) int64 {
		t.Helper()
		res, err := db.ExecContext(ctx, query, args...)
		if err != nil {
			t.Fatalf("%s: %v", query, err)
		}
		id, _ := res.LastInsertId()
		return id
	}
	var people []int64
	for i := range 3 {
		id := insert(`INSERT INTO users (email, username, password_hash, business_id) VALUES (?, ?, '', ?)`,
			fmt.Sprintf("holder-%d-%d@example.test", suffix, i), fmt.Sprintf("holder-%d-%d", suffix, i), testutil.OwnerID)
		people = append(people, id)
	}
	group := insert(`INSERT INTO user_groups (business_id, name) VALUES (?, ?)`, testutil.OwnerID, name)
	t.Cleanup(func() {
		_, _ = db.ExecContext(ctx, `DELETE FROM authorization_role_assignments WHERE role_id = ?`, role.ID)
		_, _ = db.ExecContext(ctx, `DELETE FROM user_group_members WHERE group_id = ?`, group)
		_, _ = db.ExecContext(ctx, `DELETE FROM user_groups WHERE id = ?`, group)
		for _, id := range people {
			_, _ = db.ExecContext(ctx, `DELETE FROM users WHERE id = ?`, id)
		}
	})
	// The first person holds the role directly and through the group.
	for _, id := range people {
		insert(`INSERT INTO user_group_members (group_id, user_id, business_id) VALUES (?, ?, ?)`, group, id, testutil.OwnerID)
	}
	insert(`INSERT INTO authorization_role_assignments (business_id, user_id, app_id, role_id) VALUES (?, ?, 'erp', ?)`, testutil.OwnerID, people[0], role.ID)
	insert(`INSERT INTO authorization_role_assignments (business_id, group_id, app_id, role_id, source) VALUES (?, ?, 'erp', ?, 'group')`, testutil.OwnerID, group, role.ID)

	got, err := repo.GetNormalized(ctx, testutil.OwnerID, role.ID)
	if err != nil || got.MemberCount != 3 {
		t.Errorf("get = %d people (%v), want 3", got.MemberCount, err)
	}
	page, err := repo.ListNormalized(ctx, testutil.OwnerID, domain.RoleFilter{AppID: "erp", PageSize: 100})
	if err != nil {
		t.Fatalf("list roles: %v", err)
	}
	i := slices.IndexFunc(page.Roles, func(r domain.Role) bool { return r.ID == role.ID })
	if i < 0 || page.Roles[i].MemberCount != 3 {
		t.Errorf("list does not show the role with 3 people: %+v", page.Roles)
	}
	impact, err := repo.PreviewPermissionImpact(ctx, testutil.OwnerID, role.ID, nil)
	if err != nil || impact.AffectedMemberCount != 3 {
		t.Errorf("impact = %d people (%v), want 3", impact.AffectedMemberCount, err)
	}

	// The record of a change or an archive names the same number of people.
	if _, err := repo.UpdateNormalized(ctx, testutil.OwnerID, testutil.OwnerID, domain.UpdateRoleInput{
		ID: role.ID, Name: name, ScopeRules: []string{"location:2"}, Permissions: []string{"erp:inventory:view"},
	}); err != nil {
		t.Fatalf("update a role that people hold: %v", err)
	}
	if _, err := repo.ArchiveNormalized(ctx, testutil.OwnerID, testutil.OwnerID, role.ID, "closed"); err != nil {
		t.Fatalf("archive role: %v", err)
	}
	for _, event := range []string{"role.updated", "role.archived"} {
		var people int
		if err := db.QueryRowContext(ctx, `
			SELECT CAST(JSON_EXTRACT(before_json, '$.member_count') AS SIGNED)
			FROM authorization_audit_events
			WHERE business_id = ? AND role_id = ? AND action = ?
			ORDER BY id DESC LIMIT 1`, testutil.OwnerID, role.ID, event).Scan(&people); err != nil {
			t.Errorf("%s: %v", event, err)
		} else if people != 3 {
			t.Errorf("%s records %d people, want 3", event, people)
		}
	}
}
