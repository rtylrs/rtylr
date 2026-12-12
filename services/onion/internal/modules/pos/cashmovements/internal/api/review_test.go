package api

import (
	"context"
	"fmt"
	"testing"
	"time"

	"github.com/voxire/onion/internal/modules/pos/cashmovements/internal/application"
	"github.com/voxire/onion/internal/modules/pos/cashmovements/internal/infrastructure"
	"github.com/voxire/onion/internal/testutil"
)

// A Register entry is reviewed after the fact (decisions 3 and 9), so the
// cashier who records it is never its approver, whatever their permissions.
func TestRegisterEntriesWaitForReviewWithoutAnApprover(t *testing.T) {
	db := testutil.OpenDB(t)
	cashAPI := NewCashAPI(application.NewService(context.Background(), infrastructure.NewRepository(db, usdBase)))
	a := seedRegisterTenant(t, db, testutil.OwnerID, "USD")
	ctx := registerCtx(a, "pos:cash:drop", "pos:cash:pickup", "pos:cash:approve")

	for _, entryType := range []string{"drop", "cash_out", "cash_in"} {
		clientID := fmt.Sprintf("review-%s-%d", entryType, time.Now().UnixNano())
		res, err := cashAPI.CreateRegisterEntry(ctx, entryRequest(a, clientID, entryType, 5))
		if err != nil {
			t.Fatalf("%s: %v", entryType, err)
		}
		entry := res.GetEntry()
		if entry.ApprovedBy != nil {
			t.Fatalf("%s: approved_by = %d, want unset until a manager reviews it", entryType, entry.GetApprovedBy())
		}
		if entry.GetReviewStatus() != "pending" {
			t.Fatalf("%s: review_status = %q, want pending", entryType, entry.GetReviewStatus())
		}
	}
}
