// Package api serves the reason lists over the pos.reason.v1 contract.
package api

import (
	"context"
	"errors"
	"net/http"

	"github.com/voxire/onion/internal/modules/pos/reasons/internal/application"
	"github.com/voxire/onion/internal/modules/pos/reasons/internal/domain"
	authPkg "github.com/voxire/onion/internal/platform/auth"
	"github.com/voxire/onion/internal/platform/logger"
	"github.com/voxire/onion/internal/platform/onekiterrors"
	"github.com/voxire/onion/internal/platform/tenant"
	posreasonv1 "github.com/voxire/voxie/gen/go/pos/reason/v1"
)

// ManagePermission is the business settings permission Dash's other
// settings, such as the accepted currencies, already need.
const ManagePermission = "hub:business:settings:manage"

type ReasonAPI struct {
	service *application.Service
}

func NewReasonAPI(service *application.Service) *ReasonAPI {
	return &ReasonAPI{service: service}
}

// GetReasonList is open to every member of the business: the till offers the
// list and Dash edits it. Nothing in it is private.
func (a *ReasonAPI) GetReasonList(ctx context.Context, req *posreasonv1.GetReasonListRequest) (*posreasonv1.GetReasonListResponse, error) {
	_, businessID, err := callerBusiness(ctx, "")
	if err != nil {
		return nil, err
	}
	if req == nil {
		return nil, onekiterrors.New(http.StatusBadRequest, "A reason list is required")
	}
	list, err := a.service.Get(ctx, businessID, req.GetKind())
	if err != nil {
		return nil, reasonError(ctx, businessID, err)
	}
	return &posreasonv1.GetReasonListResponse{List: toProto(list)}, nil
}

func (a *ReasonAPI) SaveReasonList(ctx context.Context, req *posreasonv1.SaveReasonListRequest) (*posreasonv1.SaveReasonListResponse, error) {
	userID, businessID, err := callerBusiness(ctx, ManagePermission)
	if err != nil {
		return nil, err
	}
	if req == nil || req.GetBody() == nil {
		return nil, onekiterrors.New(http.StatusBadRequest, "The reasons are required")
	}
	if err := req.Validate(); err != nil {
		return nil, onekiterrors.New(http.StatusBadRequest, err.Error())
	}
	body := req.GetBody()
	reasons := make([]domain.Reason, 0, len(body.GetReasons()))
	for _, r := range body.GetReasons() {
		reasons = append(reasons, domain.Reason{Code: r.GetCode(), Label: r.GetLabel()})
	}
	list, err := a.service.Save(ctx, domain.SaveInput{
		BusinessID:  businessID,
		UserID:      userID,
		Kind:        req.GetKind(),
		BaseVersion: body.GetBaseVersion(),
		Reasons:     reasons,
	})
	if err != nil {
		return nil, reasonError(ctx, businessID, err)
	}
	return &posreasonv1.SaveReasonListResponse{List: toProto(list)}, nil
}

func reasonError(ctx context.Context, businessID int64, err error) error {
	switch {
	case errors.Is(err, domain.ErrUnknownKind):
		return onekiterrors.New(http.StatusNotFound, "Reason list not found")
	case errors.Is(err, domain.ErrVersionConflict):
		return onekiterrors.New(http.StatusConflict, "Someone saved these reasons since you opened them. Reload to see their changes.")
	case errors.Is(err, domain.ErrTooManyReasons),
		errors.Is(err, domain.ErrReasonShape),
		errors.Is(err, domain.ErrUnknownCode),
		errors.Is(err, domain.ErrLabelLength),
		errors.Is(err, domain.ErrDuplicateReason),
		errors.Is(err, domain.ErrReservedReason):
		return onekiterrors.New(http.StatusBadRequest, err.Error())
	}
	logger.Ctx(ctx).Error("Failed to read or save a reason list", logger.Any("business_id", businessID), logger.Error(err))
	return onekiterrors.New(http.StatusInternalServerError, "Failed to read or save the reasons")
}

// callerBusiness resolves the signed-in user's business, once they hold
// permission when one is named.
func callerBusiness(ctx context.Context, permission string) (userID, businessID int64, err error) {
	authUser, ok := authPkg.GetAuthUser(ctx)
	if !ok || authUser == nil {
		return 0, 0, onekiterrors.PermissionDenied()
	}
	if permission != "" && !authPkg.HasDashboardPermission(authUser, permission) {
		return 0, 0, onekiterrors.PermissionDenied()
	}
	businessID, err = tenant.ResolveBusinessID(ctx, authUser.BusinessID, authUser.UserID)
	if err != nil {
		return 0, 0, onekiterrors.PermissionDenied()
	}
	return authUser.UserID, businessID, nil
}

func toProto(list domain.List) *posreasonv1.ReasonList {
	reasons := make([]*posreasonv1.Reason, 0, len(list.Reasons))
	for _, r := range list.Reasons {
		reasons = append(reasons, &posreasonv1.Reason{Code: r.Code, Label: r.Label})
	}
	return &posreasonv1.ReasonList{Kind: list.Kind, Version: list.Version, Reasons: reasons, BuiltIn: domain.BuiltIn(list.Kind)}
}
