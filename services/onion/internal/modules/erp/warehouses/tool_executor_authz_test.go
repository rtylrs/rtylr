package warehouses

import (
	"context"
	"testing"

	authPkg "github.com/voxire/onion/internal/platform/auth"
	"github.com/voxire/onion/internal/platform/authorization"
)

// The assistant reads warehouses for the people who read the list over HTTP,
// and creates one only for people who manage them.
func TestWarehouseToolsAskWhatTheirRoutesAsk(t *testing.T) {
	for _, tc := range []struct {
		permission    string
		reads, writes bool
	}{
		{"erp:inventory:view", true, false},
		{"erp:inventory:transfer", true, false},
		{"erp:warehouses:manage", true, true},
		{"erp:products:view", false, false},
	} {
		ctx := authPkg.WithAuthUser(context.Background(), &authPkg.AuthUser{UserID: 7, BusinessID: 9, EffectiveAccess: &authorization.EffectiveAccess{
			Apps: []authorization.EffectiveAppAccess{{AppID: authorization.AppERP, Licensed: true, HasAccess: true, Permissions: []string{tc.permission}}},
		}})
		for tool, want := range map[string]bool{listWarehousesToolName: tc.reads, getWarehouseToolName: tc.reads, createWarehouseToolName: tc.writes} {
			if got := requireWarehouseToolPermission(ctx, warehouseToolPermissions[tool]) == nil; got != want {
				t.Errorf("%s with %s: allowed = %v, want %v", tool, tc.permission, got, want)
			}
		}
	}
}
