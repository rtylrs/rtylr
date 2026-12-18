package application

import (
	"context"
	"errors"
	"strings"
	"testing"
)

// cancelAt is a script entry that answers nothing and cancels the request when
// the statement named by fragment runs.
func cancelAt(cancel context.CancelFunc, fragment string) scriptedQuery {
	return scriptedQuery{match: func(query string) bool {
		if strings.Contains(query, fragment) {
			cancel()
		}
		return false
	}}
}

// The person closes the page just after the invitation was claimed.
func TestAcceptInviteFinishesWithoutTheRequest(t *testing.T) {
	ctx, cancel := context.WithCancel(context.Background())
	defer cancel()
	db, fake := newFakeDB(t, []scriptedQuery{
		cancelAt(cancel, "ConsumeInviteToken"),
		inviteRowScript(inviteBusinessID),
		invitingBusinessScript(),
	})

	if _, err := newTestService(ctx, db).AcceptInvite(ctx, "live-token", acceptInvitePassword); err != nil {
		t.Fatalf("AcceptInvite: %v", err)
	}
	if provisioning, activated := acceptedBusinesses(fake); provisioning != inviteBusinessID || activated != inviteBusinessID {
		t.Fatalf("the accept stopped half way:\n%s", statementSummary(fake.Writes()))
	}
}

// When a later step fails as well, the invitation is open again.
func TestAcceptInviteReleasesTheLinkWithoutTheRequest(t *testing.T) {
	ctx, cancel := context.WithCancel(context.Background())
	defer cancel()
	db, fake := newFakeDB(t, []scriptedQuery{
		cancelAt(cancel, "ConsumeInviteToken"),
		inviteRowScript(inviteBusinessID),
		invitingBusinessScript(),
		{match: containsAny("INSERT INTO user_provisioning_states"), err: errors.New("made-up failure")},
	})

	if _, err := newTestService(ctx, db).AcceptInvite(ctx, "live-token", acceptInvitePassword); err == nil {
		t.Fatal("AcceptInvite succeeded although a step failed")
	}
	if !strings.Contains(statementSummary(fake.Writes()), "ReleaseInviteToken") {
		t.Fatalf("the invitation was not released:\n%s", statementSummary(fake.Writes()))
	}
}
