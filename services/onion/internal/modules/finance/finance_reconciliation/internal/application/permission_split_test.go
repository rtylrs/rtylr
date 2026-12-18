package application

import (
	"context"
	"testing"

	"github.com/voxire/onion/internal/modules/finance/finance_reconciliation/internal/domain"
	authPkg "github.com/voxire/onion/internal/platform/auth"
	"github.com/voxire/onion/internal/platform/authorization"
)

// memberContext is a non-owner Finance member holding exactly the given
// permissions, so the gate is judged on the grant alone.
func memberContext(permissions ...string) context.Context {
	return authPkg.WithAuthUser(context.Background(), &authPkg.AuthUser{
		UserID:     2,
		BusinessID: 1,
		EffectiveAccess: &authorization.EffectiveAccess{
			Apps: []authorization.EffectiveAppAccess{{
				AppID:       authorization.AppFinance,
				Licensed:    true,
				HasAccess:   true,
				Permissions: permissions,
			}},
		},
		ProvisioningStatus: &authorization.ProvisioningStatus{State: authorization.ProvisioningActive},
	})
}

func TestReconciliationViewingNeedsViewAndMatchingNeedsManage(t *testing.T) {
	match := domain.MatchInput{TargetType: domain.TargetTypeInvoice, BankFeedID: 5, TargetID: 7}
	cases := []struct {
		name     string
		ctx      context.Context
		canView  bool
		canMatch bool
	}{
		{name: "owner", ctx: authorizedContext(), canView: true, canMatch: true},
		{name: "member with view only", ctx: memberContext("finance:reconciliation:view"), canView: true, canMatch: false},
		{name: "member with manage", ctx: memberContext("finance:reconciliation:manage"), canView: true, canMatch: true},
		{name: "member without either", ctx: memberContext("finance:bank_feeds:view"), canView: false, canMatch: false},
	}
	for _, tc := range cases {
		t.Run(tc.name, func(t *testing.T) {
			s := &Service{repo: &mockRepo{exists: true, targetExists: true, matchID: 99}}
			if _, err := s.Overview(tc.ctx, 1); (err == nil) != tc.canView {
				t.Errorf("Overview err = %v, want allowed=%v", err, tc.canView)
			}
			if _, err := s.Match(tc.ctx, 1, match); (err == nil) != tc.canMatch {
				t.Errorf("Match err = %v, want allowed=%v", err, tc.canMatch)
			}
		})
	}
}
