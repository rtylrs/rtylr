package api

import (
	"context"
	"errors"
	"net/http"
	"time"

	"github.com/voxire/onion/internal/modules/erp/internal/recipe"
	"github.com/voxire/onion/internal/modules/erp/recipes/internal/application"
	"github.com/voxire/onion/internal/modules/erp/recipes/internal/domain"
	authPkg "github.com/voxire/onion/internal/platform/auth"
	"github.com/voxire/onion/internal/platform/authorization"
	"github.com/voxire/onion/internal/platform/logger"
	"github.com/voxire/onion/internal/platform/onekiterrors"
	"github.com/voxire/onion/internal/platform/tenant"
	erprecipev1 "github.com/voxire/voxie/gen/go/erp/recipe/v1"
)

type RecipeAPI struct {
	service *application.Service
}

func NewRecipeAPI(service *application.Service) *RecipeAPI {
	return &RecipeAPI{service: service}
}

func (a *RecipeAPI) GetRecipe(ctx context.Context, req *erprecipev1.GetRecipeRequest) (*erprecipev1.GetRecipeResponse, error) {
	businessID, _, err := recipeCaller(ctx, "erp:products:view")
	if err != nil {
		return nil, err
	}
	current, err := a.service.Get(ctx, businessID, req.GetProductId())
	if err != nil {
		return nil, recipeError(ctx, err, "Failed to read recipe")
	}
	return &erprecipev1.GetRecipeResponse{Recipe: newRecipeProto(current)}, nil
}

func (a *RecipeAPI) SaveRecipe(ctx context.Context, req *erprecipev1.SaveRecipeRequest) (*erprecipev1.SaveRecipeResponse, error) {
	businessID, userID, err := recipeCaller(ctx, "erp:products:edit")
	if err != nil {
		return nil, err
	}
	body := req.GetBody()
	if body == nil {
		return nil, onekiterrors.New(http.StatusBadRequest, "Recipe body is required")
	}
	lines := make([]domain.SaveLine, 0, len(body.GetLines()))
	for _, line := range body.GetLines() {
		quantity, parseErr := recipe.QuantityFromFloat64(line.GetQuantity())
		if parseErr != nil {
			return nil, onekiterrors.New(http.StatusBadRequest, domain.ErrInvalidQuantity.Error())
		}
		lines = append(lines, domain.SaveLine{IngredientProductID: line.GetIngredientProductId(), Quantity: quantity})
	}
	saved, err := a.service.Save(ctx, domain.SaveInput{
		BusinessID:  businessID,
		ProductID:   req.GetProductId(),
		UserID:      userID,
		BaseVersion: body.GetBaseVersion(),
		Lines:       lines,
	})
	if err != nil {
		return nil, recipeError(ctx, err, "Failed to save recipe")
	}
	return &erprecipev1.SaveRecipeResponse{Recipe: newRecipeProto(saved)}, nil
}

func recipeError(ctx context.Context, err error, fallback string) error {
	switch {
	case errors.Is(err, domain.ErrProductNotFound):
		return onekiterrors.New(http.StatusNotFound, "Product not found")
	case errors.Is(err, domain.ErrVersionConflict):
		return onekiterrors.New(http.StatusConflict, err.Error())
	case errors.Is(err, domain.ErrIngredientNotFound),
		errors.Is(err, domain.ErrTooManyLines),
		errors.Is(err, domain.ErrInvalidQuantity),
		errors.Is(err, domain.ErrSelfIngredient),
		errors.Is(err, domain.ErrDuplicateIngredient),
		errors.Is(err, domain.ErrIngredientHasRecipe),
		errors.Is(err, domain.ErrUsedAsIngredient):
		return onekiterrors.New(http.StatusBadRequest, err.Error())
	}
	logger.Ctx(ctx).Error(fallback, logger.Error(err))
	return onekiterrors.New(http.StatusInternalServerError, fallback)
}

func newRecipeProto(r domain.Recipe) *erprecipev1.Recipe {
	out := &erprecipev1.Recipe{
		ProductId: r.ProductID,
		Version:   r.Version,
		Lines:     make([]*erprecipev1.RecipeLine, 0, len(r.Lines)),
	}
	if r.UpdatedAt != nil {
		out.UpdatedAt = r.UpdatedAt.UTC().Format(time.RFC3339)
	}
	for _, line := range r.Lines {
		out.Lines = append(out.Lines, &erprecipev1.RecipeLine{
			IngredientProductId:       line.IngredientProductID,
			IngredientName:            line.IngredientName,
			IngredientUnit:            line.IngredientUnit,
			IngredientTracksInventory: line.IngredientTracksInventory,
			Quantity:                  line.Quantity.Float64(),
		})
	}
	return out
}

func recipeCaller(ctx context.Context, permission string) (businessID, userID int64, err error) {
	authUser, ok := authPkg.GetAuthUser(ctx)
	if !ok || authUser == nil || !authPkg.HasAppPermission(authUser, authorization.AppERP, permission) {
		return 0, 0, onekiterrors.PermissionDenied()
	}
	businessID, err = tenant.ResolveBusinessID(ctx, authUser.BusinessID, authUser.UserID)
	if err != nil {
		return 0, 0, onekiterrors.PermissionDenied()
	}
	return businessID, authUser.UserID, nil
}
