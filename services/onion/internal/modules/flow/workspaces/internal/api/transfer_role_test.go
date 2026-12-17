package api_test

import (
	"testing"

	flowmilestonev2 "github.com/voxire/voxie/gen/go/flow/milestone/v2"
	flowprojectv2 "github.com/voxire/voxie/gen/go/flow/project/v2"
)

// A new owner runs the project whatever role they had on it before.
func TestTransferToAViewerLetsThemEdit(t *testing.T) {
	f := newScopeFixture(t).seed(t)
	if err := memberTargetOperations()["v2 TransferProjectOwnership"](scopeCtx(scopeOwnerA, scopeBusinessA), f, scopeViewerA); err != nil {
		t.Fatalf("transfer: %v", err)
	}
	ctx := scopeCtx(scopeViewerA, scopeBusinessA)
	if _, err := f.milestoneV2.UpdateMilestone(ctx, &flowmilestonev2.UpdateMilestoneRequest{Id: f.milestoneID, Name: "Renamed"}); err != nil {
		t.Errorf("milestone: %v", err)
	}
	if _, err := f.projectV2.UpdateProjectColumn(ctx, &flowprojectv2.UpdateProjectColumnRequest{Id: f.columnID, Name: "Renamed", SortOrder: 3}); err != nil {
		t.Errorf("column: %v", err)
	}
}
