package infrastructure_test

import (
	"context"
	"errors"
	"testing"
	"time"

	"github.com/voxire/onion/internal/modules/crm/crm_sales/internal/domain"
	"github.com/voxire/onion/internal/platform/money"
)

func TestDealStageMovesLogActivitiesAndIsolateBusinesses(t *testing.T) {
	svc, db := newService(t)
	ctx := context.Background()

	bizA := time.Now().UnixMicro() + 1001
	bizB := bizA + 1
	actorA := bizA*10 + 1
	actorB := bizB*10 + 1

	t.Cleanup(func() {
		for _, stmt := range []string{
			"DELETE FROM crm_touchpoints WHERE business_id IN (?, ?)",
			"DELETE FROM crm_contracts WHERE business_id IN (?, ?)",
			"DELETE FROM crm_deals WHERE business_id IN (?, ?)",
			"DELETE FROM crm_pipeline_stages WHERE business_id IN (?, ?)",
			"DELETE FROM crm_pipelines WHERE business_id IN (?, ?)",
		} {
			_, _ = db.Exec(stmt, bizA, bizB)
		}
	})

	pipelinesA, err := svc.ListPipelines(ctx, bizA)
	if err != nil || len(pipelinesA) == 0 {
		t.Fatalf("ListPipelines A: %v (len=%d)", err, len(pipelinesA))
	}
	pipeA := pipelinesA[0]
	var openStagesA []domain.Stage
	var wonStageA, lostStageA domain.Stage
	for _, st := range pipeA.Stages {
		switch st.Kind {
		case domain.StageOpen:
			openStagesA = append(openStagesA, st)
		case domain.StageWon:
			wonStageA = st
		case domain.StageLost:
			lostStageA = st
		}
	}
	if len(openStagesA) < 2 || wonStageA.ID == 0 || lostStageA.ID == 0 {
		t.Fatalf("default pipeline missing expected stages: %+v", pipeA.Stages)
	}

	dealA, err := svc.CreateDeal(ctx, bizA, actorA, domain.DealInput{
		Title:       "Two Shots Catering",
		ContactName: "Nadia",
		Value:       money.Amount(150000),
		Billing:     domain.BillingOneTime,
		PipelineID:  pipeA.ID,
		StageID:     openStagesA[0].ID,
	})
	if err != nil {
		t.Fatalf("CreateDeal A: %v", err)
	}

	// Create a second business with its own pipeline and deal.
	pipelinesB, err := svc.ListPipelines(ctx, bizB)
	if err != nil || len(pipelinesB) == 0 {
		t.Fatalf("ListPipelines B: %v", err)
	}
	dealB, err := svc.CreateDeal(ctx, bizB, actorB, domain.DealInput{
		Title:       "Other Business Deal",
		ContactName: "Sam",
		Value:       money.Amount(80000),
		Billing:     domain.BillingOneTime,
		PipelineID:  pipelinesB[0].ID,
	})
	if err != nil {
		t.Fatalf("CreateDeal B: %v", err)
	}

	// 1. No-op move to the same stage must NOT log an activity.
	if _, err := svc.MoveDeal(ctx, bizA, actorA, dealA.ID, openStagesA[0].ID); err != nil {
		t.Fatalf("no-op MoveDeal: %v", err)
	}
	page, err := svc.ListDealActivities(ctx, bizA, dealA.ID, "", 20)
	if err != nil {
		t.Fatalf("ListDealActivities after no-op: %v", err)
	}
	if len(page.Activities) != 0 {
		t.Fatalf("no-op move logged %d activities, want 0", len(page.Activities))
	}

	// 2. Normal move from stage 0 to stage 1 logs 1 activity with from/to, actor, and timestamp.
	if _, err := svc.MoveDeal(ctx, bizA, actorA, dealA.ID, openStagesA[1].ID); err != nil {
		t.Fatalf("MoveDeal: %v", err)
	}
	page, err = svc.ListDealActivities(ctx, bizA, dealA.ID, "", 20)
	if err != nil {
		t.Fatalf("ListDealActivities after normal move: %v", err)
	}
	if len(page.Activities) != 1 {
		t.Fatalf("activities after normal move = %d, want 1", len(page.Activities))
	}
	normal := page.Activities[0]
	if normal.Type != "stage_change" || normal.CreatedBy != actorA || !normal.OccurredAt.Equal(clock) {
		t.Fatalf("normal stage activity metadata = %+v", normal)
	}
	if normal.Outcome != "open" || normal.FromStage != openStagesA[0].Name || normal.ToStage != openStagesA[1].Name || normal.LostReason != "" {
		t.Fatalf("normal stage activity details = %+v, want from=%q to=%q", normal, openStagesA[0].Name, openStagesA[1].Name)
	}

	// 3. Move to lost with a reason logs an activity including the reason.
	if _, err := svc.LoseDeal(ctx, bizA, actorA, dealA.ID, "Price too high"); err != nil {
		t.Fatalf("LoseDeal: %v", err)
	}
	page, err = svc.ListDealActivities(ctx, bizA, dealA.ID, "", 20)
	if err != nil {
		t.Fatalf("ListDealActivities after lose: %v", err)
	}
	if len(page.Activities) != 2 {
		t.Fatalf("activities after lose = %d, want 2", len(page.Activities))
	}
	lost := page.Activities[0]
	if lost.Type != "stage_change" || lost.Outcome != "lost" || lost.FromStage != openStagesA[1].Name || lost.ToStage != lostStageA.Name || lost.LostReason != "Price too high" || lost.Notes != "" {
		t.Fatalf("lost stage activity = %+v", lost)
	}

	// 4. Calling LoseDeal again when already lost in the same stage is a no-op on both reason and timeline.
	afterRepeat, err := svc.LoseDeal(ctx, bizA, actorA, dealA.ID, "Different reason")
	if err != nil {
		t.Fatalf("repeat LoseDeal: %v", err)
	}
	if afterRepeat.LostReason != "Price too high" {
		t.Fatalf("repeat LoseDeal overwrote lost_reason to %q, want %q", afterRepeat.LostReason, "Price too high")
	}
	page, err = svc.ListDealActivities(ctx, bizA, dealA.ID, "", 20)
	if err != nil {
		t.Fatalf("ListDealActivities after repeat lose: %v", err)
	}
	if len(page.Activities) != 2 {
		t.Fatalf("repeat lose to same stage logged activity: got %d, want 2", len(page.Activities))
	}

	// 5. ReopenDeal clears lost_reason, logs an open transition, and updates LastActivityAt.
	reopened, err := svc.ReopenDeal(ctx, bizA, actorA, dealA.ID, openStagesA[0].ID)
	if err != nil {
		t.Fatalf("ReopenDeal: %v", err)
	}
	if reopened.LostReason != "" || reopened.LastActivityAt == nil || !reopened.LastActivityAt.Equal(clock) {
		t.Fatalf("reopened deal = %+v, want empty lost_reason and LastActivityAt=%v", reopened, clock)
	}
	page, err = svc.ListDealActivities(ctx, bizA, dealA.ID, "", 20)
	if err != nil {
		t.Fatalf("ListDealActivities after reopen: %v", err)
	}
	if len(page.Activities) != 3 {
		t.Fatalf("activities after reopen = %d, want 3", len(page.Activities))
	}
	reopenAct := page.Activities[0]
	if reopenAct.Type != "stage_change" || reopenAct.Outcome != "open" || reopenAct.FromStage != lostStageA.Name || reopenAct.ToStage != openStagesA[0].Name || reopenAct.LostReason != "" {
		t.Fatalf("reopen stage activity = %+v", reopenAct)
	}

	// 6. Move to won logs an activity marked won.
	if _, _, err := svc.WinDeal(ctx, bizA, actorA, dealA.ID, domain.WinDealInput{}); err != nil {
		t.Fatalf("WinDeal: %v", err)
	}
	page, err = svc.ListDealActivities(ctx, bizA, dealA.ID, "", 20)
	if err != nil {
		t.Fatalf("ListDealActivities after win: %v", err)
	}
	if len(page.Activities) != 4 {
		t.Fatalf("activities after win = %d, want 4", len(page.Activities))
	}
	won := page.Activities[0]
	if won.Type != "stage_change" || won.Outcome != "won" || won.FromStage != openStagesA[0].Name || won.ToStage != wonStageA.Name || won.LostReason != "" {
		t.Fatalf("won stage activity = %+v", won)
	}

	// 7. System stage_change activities cannot be deleted via the API.
	if err := svc.DeleteActivity(ctx, bizA, won.ID); !errors.Is(err, domain.ErrActivityImmutable) {
		t.Fatalf("DeleteActivity(stage_change) err = %v, want ErrActivityImmutable", err)
	}
	afterDeleteAttempt, err := svc.ListDealActivities(ctx, bizA, dealA.ID, "", 20)
	if err != nil || len(afterDeleteAttempt.Activities) != 4 {
		t.Fatalf("activities after blocked delete = %d (err=%v), want 4", len(afterDeleteAttempt.Activities), err)
	}

	// 6. Two businesses: Business B's deal has 0 activities and cannot read Business A's deal activities.
	pageB, err := svc.ListDealActivities(ctx, bizB, dealB.ID, "", 20)
	if err != nil {
		t.Fatalf("ListDealActivities B: %v", err)
	}
	if len(pageB.Activities) != 0 {
		t.Fatalf("business A stage changes leaked into business B: %+v", pageB.Activities)
	}
	if _, err := svc.ListDealActivities(ctx, bizB, dealA.ID, "", 20); err == nil {
		t.Fatal("business B read business A's deal activities, want error")
	}
}
