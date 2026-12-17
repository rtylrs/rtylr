package api_test

import (
	"context"
	"database/sql"
	"slices"
	"testing"

	"github.com/voxire/onion/internal/modules/flow/workspaces/internal/api"
	flowmilestonev1 "github.com/voxire/voxie/gen/go/flow/milestone/v1"
	flowmilestonev2 "github.com/voxire/voxie/gen/go/flow/milestone/v2"
	flowprojectv1 "github.com/voxire/voxie/gen/go/flow/project/v1"
	flowprojectv2 "github.com/voxire/voxie/gen/go/flow/project/v2"
	flowstatusv2 "github.com/voxire/voxie/gen/go/flow/status/v2"
)

func scopeColumnIDs(t *testing.T, db *sql.DB, projectID int64) []int64 {
	t.Helper()
	rows, err := db.QueryContext(context.Background(), "SELECT id FROM flow_statuses WHERE project_id = ? ORDER BY sort_order, id", projectID)
	if err != nil {
		t.Fatalf("read columns: %v", err)
	}
	defer func() { _ = rows.Close() }()
	var ids []int64
	for rows.Next() {
		var id int64
		if err := rows.Scan(&id); err != nil {
			t.Fatalf("scan column: %v", err)
		}
		ids = append(ids, id)
	}
	if err := rows.Err(); err != nil {
		t.Fatalf("read columns: %v", err)
	}
	return ids
}

// TestProjectEditsTakeAProjectRole runs each write as everyone in the business.
// Columns and milestones take the member role, like creating one. Statuses, and
// deleting a milestone, take the admin role. The business's owner and admins
// need no project row.
func TestProjectEditsTakeAProjectRole(t *testing.T) {
	members := []int64{scopeOwnerA, scopeAdminA, scopeLeadA, scopeMemberA, scopeRosterA}
	admins := []int64{scopeOwnerA, scopeAdminA, scopeLeadA}
	everyone := []int64{scopeOwnerA, scopeAdminA, scopeLeadA, scopeMemberA, scopeRosterA, scopeViewerA, scopeInvitee}

	shared := newScopeFixture(t)
	statuses := api.NewStatusAPIV2(shared.service)
	operations := []struct {
		name    string
		allowed []int64
		run     func(ctx context.Context, f *scopeFixture) error
	}{
		{"v1 UpdateProjectColumn", members, func(ctx context.Context, f *scopeFixture) error {
			_, err := f.projectV1.UpdateProjectColumn(ctx, &flowprojectv1.UpdateProjectColumnRequest{Id: f.columnID, Name: "Renamed"})
			return err
		}},
		{"v2 UpdateProjectColumn", members, func(ctx context.Context, f *scopeFixture) error {
			_, err := f.projectV2.UpdateProjectColumn(ctx, &flowprojectv2.UpdateProjectColumnRequest{Id: f.columnID, Name: "Renamed", SortOrder: 3})
			return err
		}},
		{"v1 DeleteProjectColumn", members, func(ctx context.Context, f *scopeFixture) error {
			_, err := f.projectV1.DeleteProjectColumn(ctx, &flowprojectv1.DeleteProjectColumnRequest{Id: f.columnID})
			return err
		}},
		{"v2 DeleteProjectColumn", members, func(ctx context.Context, f *scopeFixture) error {
			_, err := f.projectV2.DeleteProjectColumn(ctx, &flowprojectv2.DeleteProjectColumnRequest{Id: f.columnID})
			return err
		}},
		{"v1 UpdateMilestone", members, func(ctx context.Context, f *scopeFixture) error {
			_, err := f.milestoneV1.UpdateMilestone(ctx, &flowmilestonev1.UpdateMilestoneRequest{Id: f.milestoneID, Name: "Renamed"})
			return err
		}},
		{"v2 UpdateMilestone", members, func(ctx context.Context, f *scopeFixture) error {
			_, err := f.milestoneV2.UpdateMilestone(ctx, &flowmilestonev2.UpdateMilestoneRequest{Id: f.milestoneID, Name: "Renamed"})
			return err
		}},
		{"v2 DeleteMilestone", admins, func(ctx context.Context, f *scopeFixture) error {
			_, err := f.milestoneV2.DeleteMilestone(ctx, &flowmilestonev2.DeleteMilestoneRequest{Id: f.milestoneID})
			return err
		}},
		{"v2 UpdateStatus", admins, func(ctx context.Context, f *scopeFixture) error {
			_, err := statuses.UpdateStatus(ctx, &flowstatusv2.UpdateStatusRequest{Id: f.columnID, Body: &flowstatusv2.UpdateStatusBody{
				Name: "Renamed", Bucket: "active", LegacyStatus: "in_progress", Color: "#222222", SortOrder: 9,
			}})
			return err
		}},
		{"v2 ReorderStatuses", admins, func(ctx context.Context, f *scopeFixture) error {
			ids := scopeColumnIDs(t, f.db, f.projectID)
			slices.Reverse(ids)
			_, err := statuses.ReorderStatuses(ctx, &flowstatusv2.ReorderStatusesRequest{ProjectId: &f.projectID, StatusIds: ids})
			return err
		}},
		{"v2 DeleteStatus", admins, func(ctx context.Context, f *scopeFixture) error {
			_, err := statuses.DeleteStatus(ctx, &flowstatusv2.DeleteStatusRequest{Id: f.columnID})
			return err
		}},
	}
	for _, op := range operations {
		t.Run(op.name, func(t *testing.T) {
			f := shared.seed(t)
			scopeExec(t, f.db, `INSERT INTO flow_workspace_members (workspace_id, user_id, role) VALUES (?, ?, 'member')`, f.workspaceID, scopeRosterA)
			scopeExec(t, f.db, `INSERT INTO flow_statuses (business_id, project_id, name, bucket, legacy_status, color, sort_order, is_default, created_by)
VALUES (?, ?, 'Later', 'active', 'in_progress', '#111111', 5, FALSE, ?)`, scopeBusinessA, f.projectID, scopeOwnerA)
			for _, userID := range everyone {
				// A fresh row each time, because a delete takes it away.
				scopeExec(t, f.db, "DELETE FROM flow_statuses WHERE id = ?", f.columnID)
				f.columnID = scopeExec(t, f.db, `INSERT INTO flow_statuses (business_id, project_id, name, bucket, legacy_status, color, sort_order, is_default, created_by)
VALUES (?, ?, 'Doing', 'active', 'in_progress', '#111111', 9, FALSE, ?)`, scopeBusinessA, f.projectID, scopeOwnerA)
				f.milestoneID = scopeExec(t, f.db, `INSERT INTO flow_milestones (business_id, project_id, name, created_by) VALUES (?, ?, 'Launch', ?)`,
					scopeBusinessA, f.projectID, scopeOwnerA)

				before, orderBefore := f.state(t), scopeColumnIDs(t, f.db, f.projectID)
				err := op.run(scopeCtx(userID, scopeBusinessA), f)
				if slices.Contains(op.allowed, userID) {
					if err != nil {
						t.Errorf("user %d: %v, want allowed", userID, err)
					}
					if f.state(t) == before && slices.Equal(scopeColumnIDs(t, f.db, f.projectID), orderBefore) {
						t.Errorf("user %d: nothing changed", userID)
					}
					continue
				}
				if err == nil {
					t.Errorf("user %d: allowed, want refused", userID)
				}
				if f.state(t) != before || !slices.Equal(scopeColumnIDs(t, f.db, f.projectID), orderBefore) {
					t.Errorf("user %d: a refused call changed the project", userID)
				}
			}
		})
	}
}

// Saving without a change is not a refusal.
func TestSavingAColumnOrMilestoneUnchanged(t *testing.T) {
	f := newScopeFixture(t).seed(t)
	ctx := scopeCtx(scopeMemberA, scopeBusinessA)
	if _, err := f.projectV2.UpdateProjectColumn(ctx, &flowprojectv2.UpdateProjectColumnRequest{Id: f.columnID, Name: "Doing", SortOrder: 9}); err != nil {
		t.Errorf("column: %v", err)
	}
	if _, err := f.milestoneV2.UpdateMilestone(ctx, &flowmilestonev2.UpdateMilestoneRequest{Id: f.milestoneID, Name: "Launch"}); err != nil {
		t.Errorf("milestone: %v", err)
	}
}
