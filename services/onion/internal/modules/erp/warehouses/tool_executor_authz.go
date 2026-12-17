package warehouses

import (
	"context"
	"slices"

	authPkg "github.com/voxire/onion/internal/platform/auth"
	"github.com/voxire/onion/internal/platform/authorization"
	"github.com/voxire/onion/internal/platform/onekiterrors"
)

type warehouseToolPermission struct {
	app authorization.AppID
	// anyOf are the permissions that each let the tool run.
	anyOf []string
}

// readWarehousePermissions is who reads the warehouse list over HTTP.
var readWarehousePermissions = []string{"erp:inventory:view", "erp:inventory:transfer", "erp:warehouses:manage"}

// warehouseToolPermissions is the module's tool allowlist: it maps every tool
// this module dispatches to the permission the same operation requires on its
// HTTP twin, so the Caret surface cannot bypass route authorization. A tool
// absent from this map is never executed, which keeps a newly dispatched tool
// denied until its permission is declared here.
var warehouseToolPermissions = map[string]warehouseToolPermission{
	getWarehouseToolName:    {app: authorization.AppERP, anyOf: readWarehousePermissions},
	listWarehousesToolName:  {app: authorization.AppERP, anyOf: readWarehousePermissions},
	createWarehouseToolName: {app: authorization.AppERP, anyOf: []string{"erp:warehouses:manage"}},
}

func requireWarehouseToolPermission(ctx context.Context, required warehouseToolPermission) error {
	authUser, ok := authPkg.GetAuthUser(ctx)
	if !ok || authUser == nil || authUser.UserID <= 0 {
		return onekiterrors.PermissionDenied()
	}
	if !slices.ContainsFunc(required.anyOf, func(permission string) bool {
		return authPkg.HasAppPermission(authUser, required.app, permission)
	}) {
		return onekiterrors.PermissionDenied()
	}
	return nil
}
