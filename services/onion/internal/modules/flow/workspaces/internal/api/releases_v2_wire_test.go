package api

import (
	"strings"
	"testing"

	flowprojectv2 "github.com/voxire/voxie/gen/go/flow/project/v2"
)

// The generated validator runs before CreateProjectRelease, so more than 500
// task ids never reach the handler.
func TestCreateProjectReleaseRequestCapsTaskIDs(t *testing.T) {
	ids := func(n int) []int64 {
		out := make([]int64, n)
		for i := range out {
			out[i] = int64(i + 1)
		}
		return out
	}
	ok := flowprojectv2.CreateProjectReleaseRequest{ProjectId: 1, Version: "v1.4", TaskIds: ids(500)}
	if err := ok.Validate(); err != nil {
		t.Fatalf("500 task ids: %v", err)
	}
	tooMany := flowprojectv2.CreateProjectReleaseRequest{ProjectId: 1, Version: "v1.4", TaskIds: ids(501)}
	err := tooMany.Validate()
	if err == nil || !strings.Contains(err.Error(), "task_ids must have at most 500 items") {
		t.Fatalf("501 task ids: %v", err)
	}
}
