package domain

import "testing"

func TestOverdueStage(t *testing.T) {
	want := map[int]int{
		-1: OverdueStageNone, 0: OverdueStageNone,
		1: OverdueStageDay, 3: OverdueStageDay, 4: OverdueStageNone, 6: OverdueStageNone,
		7: OverdueStageWeek, 9: OverdueStageWeek, 10: OverdueStageNone, 29: OverdueStageNone,
		30: OverdueStageMonth, 32: OverdueStageMonth, 33: OverdueStageNone, 365: OverdueStageNone,
	}
	for days, stage := range want {
		if got := OverdueStage(days); got != stage {
			t.Errorf("OverdueStage(%d) = %d, want %d", days, got, stage)
		}
	}
	if OverdueLookback != 32 {
		t.Errorf("the job looks back %d days, but the last notice can go out 32 days late", OverdueLookback)
	}
}
