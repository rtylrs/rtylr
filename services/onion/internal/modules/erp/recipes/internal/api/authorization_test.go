package api

import (
	"context"
	"errors"
	"net/http"
	"testing"

	authPkg "github.com/voxire/onion/internal/platform/auth"
	"github.com/voxire/onion/internal/platform/authorization"
	"github.com/voxire/onion/internal/platform/onekiterrors"
	erprecipev1 "github.com/voxire/voxie/gen/go/erp/recipe/v1"
)

// The service is nil, so reaching it would panic: a pass proves the
// permission is checked first.
func TestRecipeAPIRequiresPermissionBeforeServiceAccess(t *testing.T) {
	user := &authPkg.AuthUser{
		UserID: 7, BusinessID: 9,
		EffectiveAccess: &authorization.EffectiveAccess{Apps: []authorization.EffectiveAppAccess{{
			AppID: authorization.AppERP, Licensed: true, HasAccess: true,
		}}},
	}
	ctx := authPkg.WithAuthUser(context.Background(), user)
	api := NewRecipeAPI(nil)

	cases := []struct {
		name        string
		permissions []string
		call        func() error
	}{
		{name: "read without view", call: func() error {
			_, err := api.GetRecipe(ctx, &erprecipev1.GetRecipeRequest{ProductId: 1})
			return err
		}},
		{name: "save with view only", permissions: []string{"erp:products:view"}, call: func() error {
			_, err := api.SaveRecipe(ctx, &erprecipev1.SaveRecipeRequest{ProductId: 1, Body: &erprecipev1.SaveRecipeBody{}})
			return err
		}},
		{name: "save with create only", permissions: []string{"erp:products:create"}, call: func() error {
			_, err := api.SaveRecipe(ctx, &erprecipev1.SaveRecipeRequest{ProductId: 1, Body: &erprecipev1.SaveRecipeBody{}})
			return err
		}},
	}
	for _, tc := range cases {
		t.Run(tc.name, func(t *testing.T) {
			user.EffectiveAccess.Apps[0].Permissions = tc.permissions
			var httpErr *onekiterrors.Error
			if err := tc.call(); !errors.As(err, &httpErr) || int(httpErr.GetStatusCode()) != http.StatusForbidden {
				t.Fatalf("error = %v, want forbidden", err)
			}
		})
	}
}

