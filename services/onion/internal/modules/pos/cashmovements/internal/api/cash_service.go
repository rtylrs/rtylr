package api

import (
	"context"
	"errors"
	"net/http"
	"strings"
	"time"

	"github.com/voxire/onion/internal/modules/pos/cashmovements/internal/application"
	"github.com/voxire/onion/internal/modules/pos/cashmovements/internal/domain"
	authPkg "github.com/voxire/onion/internal/platform/auth"
	"github.com/voxire/onion/internal/platform/authorization"
	"github.com/voxire/onion/internal/platform/currency"
	"github.com/voxire/onion/internal/platform/logger"
	"github.com/voxire/onion/internal/platform/onekiterrors"
	"github.com/voxire/onion/internal/platform/poshistory"
	"github.com/voxire/onion/internal/platform/posoperator"
	"github.com/voxire/onion/internal/platform/tenant"
	poscashv1 "github.com/voxire/voxie/gen/go/pos/cash/v1"
)

type CashAPI struct {
	Service *application.Service
	// Gate checks Use the Register, against the PIN employee when the entry
	// carries their token. A nil Gate refuses every token.
	Gate *posoperator.Gate
	// ReceiptLinks checks a receipt photo link is this business's CDN
	// upload. A nil ReceiptLinks refuses every photo.
	ReceiptLinks ReceiptLinks
	// History records each Register write in the POS History. A nil History
	// refuses every Register write.
	History poshistory.Recorder
}

// ReceiptLinks reports whether a link is exactly a CDN upload of the
// business. The CDN's FileURLs provides it.
type ReceiptLinks interface {
	BelongsTo(ctx context.Context, businessID int64, rawURL string) (bool, error)
}

type receiptLinkSigner interface {
	SignForBusiness(ctx context.Context, businessID int64, rawURL string) (string, error)
}

type receiptLinkCanonicalizer interface {
	CanonicalURL(rawURL string) string
}

func (a *CashAPI) canonicalReceiptLink(rawURL string) string {
	trimmed := strings.TrimSpace(rawURL)
	if trimmed == "" {
		return ""
	}
	if canon, ok := a.ReceiptLinks.(receiptLinkCanonicalizer); ok {
		return canon.CanonicalURL(trimmed)
	}
	return trimmed
}

func (a *CashAPI) signReceiptLink(ctx context.Context, businessID int64, rawURL *string) *string {
	if rawURL == nil || *rawURL == "" {
		return rawURL
	}
	signer, ok := a.ReceiptLinks.(receiptLinkSigner)
	if !ok {
		return rawURL
	}
	signed, err := signer.SignForBusiness(ctx, businessID, *rawURL)
	if err != nil {
		logger.Ctx(ctx).Warn("pos/cashmovements: failed to sign receipt url", logger.Error(err))
		return rawURL
	}
	return ptrString(signed)
}

// checkReceiptLink refuses a receipt photo link that is not this business's
// own CDN upload, so a till cannot attach an outside URL or another
// business's file.
func (a *CashAPI) checkReceiptLink(ctx context.Context, businessID int64, link string) error {
	if a.ReceiptLinks == nil {
		// A server set up without the check: the till should keep the
		// photo and retry, not drop it as rejected.
		return onekiterrors.New(http.StatusServiceUnavailable, "Receipt photos cannot be attached right now")
	}
	owned, err := a.ReceiptLinks.BelongsTo(ctx, businessID, link)
	if err != nil {
		return onekiterrors.New(http.StatusInternalServerError, "Failed to check the receipt photo")
	}
	if !owned {
		return onekiterrors.New(http.StatusBadRequest, "The receipt photo must be uploaded by this business")
	}
	return nil
}

func NewCashAPI(service *application.Service) *CashAPI {
	return &CashAPI{Service: service}
}

func (a *CashAPI) ListCashMovements(ctx context.Context, req *poscashv1.ListCashMovementsRequest) (*poscashv1.ListCashMovementsResponse, error) {
	user, err := requireCashPermission(ctx, "pos:cash:view")
	if err != nil {
		return nil, err
	}
	businessID, businessErr := tenant.ResolveBusinessID(ctx, user.BusinessID, user.UserID)
	if businessErr != nil {
		return nil, onekiterrors.PermissionDenied()
	}

	movements, listErr := a.Service.ListBySession(ctx, businessID, req.GetSessionId())
	if listErr != nil {
		return nil, onekiterrors.New(http.StatusInternalServerError, "Failed to list cash movements")
	}

	payloads := make([]*poscashv1.CashMovement, 0, len(movements))
	for _, movement := range movements {
		movement.AttachmentURL = a.signReceiptLink(ctx, businessID, movement.AttachmentURL)
		payloads = append(payloads, cashMovementToProto(movement))
	}

	return &poscashv1.ListCashMovementsResponse{Movements: payloads}, nil
}

// ListSafeBalances returns the cash in one location's safe per currency.
func (a *CashAPI) ListSafeBalances(ctx context.Context, req *poscashv1.ListSafeBalancesRequest) (*poscashv1.ListSafeBalancesResponse, error) {
	user, err := requireCashPermission(ctx, "pos:cash:view")
	if err != nil {
		return nil, err
	}
	businessID, businessErr := tenant.ResolveBusinessID(ctx, user.BusinessID, user.UserID)
	if businessErr != nil {
		return nil, onekiterrors.PermissionDenied()
	}
	balances, listErr := a.Service.SafeBalances(ctx, businessID, req.GetLocationId())
	if listErr != nil {
		return nil, mapCashMovementError(listErr, "Failed to list safe balances")
	}
	payloads := make([]*poscashv1.SafeBalance, 0, len(balances))
	for _, balance := range balances {
		payloads = append(payloads, &poscashv1.SafeBalance{Currency: balance.Currency, Amount: balance.Amount.Float64()})
	}
	return &poscashv1.ListSafeBalancesResponse{Balances: payloads}, nil
}

// registerEntryTypes are the entry types the Register records.
var registerEntryTypes = map[string]bool{
	domain.TypeDrop:            true,
	domain.TypeCashOut:         true,
	domain.TypeCashIn:          true,
	domain.TypeCustomerPayment: true,
	domain.TypeCustomerDeposit: true,
	domain.TypeExpense:         true,
}

func (a *CashAPI) CreateRegisterEntry(ctx context.Context, req *poscashv1.CreateRegisterEntryRequest) (*poscashv1.CreateRegisterEntryResponse, error) {
	entryType := strings.TrimSpace(req.GetType())
	if !registerEntryTypes[entryType] {
		return nil, onekiterrors.New(http.StatusBadRequest, "Unknown register entry type")
	}
	device := authPkg.DeviceCtx(ctx).User
	if device == nil {
		return nil, onekiterrors.PermissionDenied()
	}
	businessID, businessErr := tenant.ResolveBusinessID(ctx, device.BusinessID, device.UserID)
	if businessErr != nil {
		return nil, onekiterrors.PermissionDenied()
	}
	amount, amountErr := currency.AmountFromFloat64(req.GetAmount())
	if amountErr != nil {
		return nil, onekiterrors.New(http.StatusBadRequest, "Amount must have at most three decimal places")
	}
	var occurredAt *time.Time
	if raw := strings.TrimSpace(req.GetOccurredAt()); raw != "" {
		parsed, parseErr := time.Parse(time.RFC3339, raw)
		if parseErr != nil {
			return nil, onekiterrors.New(http.StatusBadRequest, "occurred_at must be an RFC 3339 time")
		}
		occurredAt = &parsed
	}
	actor, actorErr := a.resolveRegisterActor(ctx, device, businessID, req.GetBranchId(), strings.TrimSpace(req.GetOperatorToken()), occurredAt)
	if actorErr != nil {
		return nil, actorErr
	}
	if err := a.requireHistory(); err != nil {
		return nil, err
	}
	clientEntryID := strings.TrimSpace(req.GetClientEntryId())
	attachmentURL := a.canonicalReceiptLink(req.GetAttachmentUrl())
	if attachmentURL != "" {
		if err := a.checkReceiptLink(ctx, businessID, attachmentURL); err != nil {
			return nil, err
		}
	}

	input := cashMovementInput(businessID, req.GetBranchId(), req.GetTerminalId(), req.GetSessionId(), actor.EmployeeID, amount, req.GetReason())
	input.RecordedByUserID = actor.RecorderID
	input.PosUserID = actor.PosUserID
	input.Type = entryType
	input.CustomerID = req.GetCustomerId()
	input.ClientEntryID = &clientEntryID
	input.Currency = req.GetCurrency()
	input.TillRate = req.GetExchangeRate()
	input.PaymentMethod = strings.TrimSpace(req.GetPaymentMethod())
	input.CategoryID = ptrInt64(req.GetCategoryId())
	input.Source = strings.TrimSpace(req.GetSource())
	input.ReferenceNumber = ptrString(req.GetReferenceNumber())
	input.ReceiptName = ptrString(req.GetReceiptName())
	input.AttachmentURL = ptrString(attachmentURL)
	input.Description = ptrString(req.GetDescription())
	input.OccurredAt = occurredAt

	entry, duplicate, createErr := a.Service.CreateEntry(ctx, input)
	// A customer entry that is recorded but not yet applied to the customer
	// is still in the drawer, so its History lines are written before the
	// till is told to send it again.
	notApplied := errors.Is(createErr, domain.ErrEntryNotApplied)
	if createErr != nil && !notApplied {
		return nil, mapCashMovementError(createErr, "Failed to record register entry")
	}
	// The entry's line describes it as first stored, so it is written
	// before a retry can fill the photo slot. A retried create records it
	// again; it lands once.
	if err := a.record(ctx, recordedEvent(entry)); err != nil {
		return nil, err
	}
	// A rate a manager should look at gets its own line, so the History
	// shows it and its review can be found. The entry stands either way.
	if entry.RateFlag != "" {
		if err := a.record(ctx, rateFlaggedEvent(entry)); err != nil {
			return nil, err
		}
	}
	if notApplied {
		return nil, mapCashMovementError(createErr, "Failed to record register entry")
	}
	// A retried create can carry a photo the first attempt did not, such as
	// one uploaded while the first attempt was still on its way: it fills
	// the stored entry's empty slot. A photo already there is kept.
	if duplicate && attachmentURL != "" {
		photoOwed := false
		if entry.AttachmentURL == nil {
			attached, attachErr := a.Service.AttachReceipt(ctx, businessID, req.GetBranchId(), entry.ID, attachmentURL)
			if attachErr != nil && !errors.Is(attachErr, domain.ErrReceiptAttached) {
				return nil, mapCashMovementError(attachErr, "Failed to attach the receipt photo")
			}
			if attachErr == nil {
				entry = attached
				photoOwed = true
			}
		} else if *entry.AttachmentURL == attachmentURL {
			// An earlier retry may have filled the slot and then failed to
			// write the photo's line.
			owed, err := a.photoLineOwed(ctx, entry)
			if err != nil {
				return nil, err
			}
			photoOwed = owed
		}
		if photoOwed {
			if err := a.record(ctx, receiptEvent(entry, actor)); err != nil {
				return nil, err
			}
		}
	}
	entry.AttachmentURL = a.signReceiptLink(ctx, businessID, entry.AttachmentURL)
	return &poscashv1.CreateRegisterEntryResponse{Entry: cashMovementToProto(entry), Duplicate: duplicate}, nil
}

// CreateCurrencySwap records a currency swap inside the drawer: two linked
// Register entries under the PIN employee, at the same location and session.
// Like any Register entry it needs Use the Register at the till's location.
func (a *CashAPI) CreateCurrencySwap(ctx context.Context, req *poscashv1.CreateCurrencySwapRequest) (*poscashv1.CreateCurrencySwapResponse, error) {
	device := authPkg.DeviceCtx(ctx).User
	if device == nil {
		return nil, onekiterrors.PermissionDenied()
	}
	businessID, businessErr := tenant.ResolveBusinessID(ctx, device.BusinessID, device.UserID)
	if businessErr != nil {
		return nil, onekiterrors.PermissionDenied()
	}
	outAmount, outErr := currency.AmountFromFloat64(req.GetOutAmount())
	inAmount, inErr := currency.AmountFromFloat64(req.GetInAmount())
	if outErr != nil || inErr != nil {
		return nil, onekiterrors.New(http.StatusBadRequest, "Amount must have at most three decimal places")
	}
	var occurredAt *time.Time
	if raw := strings.TrimSpace(req.GetOccurredAt()); raw != "" {
		parsed, parseErr := time.Parse(time.RFC3339, raw)
		if parseErr != nil {
			return nil, onekiterrors.New(http.StatusBadRequest, "occurred_at must be an RFC 3339 time")
		}
		occurredAt = &parsed
	}
	actor, actorErr := a.resolveRegisterActor(ctx, device, businessID, req.GetBranchId(), strings.TrimSpace(req.GetOperatorToken()), occurredAt)
	if actorErr != nil {
		return nil, actorErr
	}
	if err := a.requireHistory(); err != nil {
		return nil, err
	}

	swapKey := strings.TrimSpace(req.GetSwapKey())
	leg := func(amount currency.Amount, code, rate string) domain.CreateCashMovementInput {
		input := cashMovementInput(businessID, req.GetBranchId(), req.GetTerminalId(), req.GetSessionId(), actor.EmployeeID, amount, req.GetReason())
		input.RecordedByUserID = actor.RecorderID
		input.PosUserID = actor.PosUserID
		input.SwapKey = &swapKey
		input.Currency = code
		input.TillRate = rate
		input.OccurredAt = occurredAt
		return input
	}
	swap, duplicate, err := a.Service.CreateSwap(ctx, domain.CreateSwapInput{
		Out: leg(outAmount, req.GetOutCurrency(), req.GetOutExchangeRate()),
		In:  leg(inAmount, req.GetInCurrency(), req.GetInExchangeRate()),
	})
	if err != nil {
		return nil, mapCashMovementError(err, "Failed to record currency swap")
	}
	// Each leg's line and the swap's line are written after the legs are
	// stored; a retried swap writes them again and each lands once.
	for _, entry := range []domain.CashMovement{swap.Out, swap.In} {
		if err := a.record(ctx, recordedEvent(entry)); err != nil {
			return nil, err
		}
	}
	if err := a.record(ctx, swappedEvent(swap)); err != nil {
		return nil, err
	}
	for _, entry := range []domain.CashMovement{swap.Out, swap.In} {
		if entry.RateFlag != "" {
			if err := a.record(ctx, rateFlaggedEvent(entry)); err != nil {
				return nil, err
			}
		}
	}
	return &poscashv1.CreateCurrencySwapResponse{
		Swap: &poscashv1.CurrencySwap{
			SwapKey: swap.Key,
			OutLeg:  cashMovementToProto(swap.Out),
			InLeg:   cashMovementToProto(swap.In),
		},
		Duplicate: duplicate,
	}, nil
}

// AttachRegisterReceipt adds the receipt photo to a Register entry made at
// this till that has none, such as one recorded offline. It needs Use the
// Register at the till, for the PIN employee signed in now or the device.
func (a *CashAPI) AttachRegisterReceipt(ctx context.Context, req *poscashv1.AttachRegisterReceiptRequest) (*poscashv1.AttachRegisterReceiptResponse, error) {
	device := authPkg.DeviceCtx(ctx).User
	if device == nil {
		return nil, onekiterrors.PermissionDenied()
	}
	businessID, businessErr := tenant.ResolveBusinessID(ctx, device.BusinessID, device.UserID)
	if businessErr != nil {
		return nil, onekiterrors.PermissionDenied()
	}
	actor, actorErr := a.resolveRegisterActor(ctx, device, businessID, req.GetBranchId(), strings.TrimSpace(req.GetOperatorToken()), nil)
	if actorErr != nil {
		return nil, actorErr
	}
	if err := a.requireHistory(); err != nil {
		return nil, err
	}
	attachmentURL := a.canonicalReceiptLink(req.GetAttachmentUrl())
	if err := a.checkReceiptLink(ctx, businessID, attachmentURL); err != nil {
		return nil, err
	}
	entry, err := a.Service.AttachReceipt(ctx, businessID, req.GetBranchId(), req.GetId(), attachmentURL)
	if err != nil {
		return nil, mapCashMovementError(err, "Failed to attach the receipt photo")
	}
	if err := a.record(ctx, receiptEvent(entry, actor)); err != nil {
		return nil, err
	}
	entry.AttachmentURL = a.signReceiptLink(ctx, businessID, entry.AttachmentURL)
	return &poscashv1.AttachRegisterReceiptResponse{Entry: cashMovementToProto(entry)}, nil
}

func (a *CashAPI) CashDrop(ctx context.Context, req *poscashv1.CashDropRequest) (*poscashv1.CashDropResponse, error) {
	user, err := requireCashPermission(ctx, "pos:cash:drop")
	if err != nil {
		return nil, err
	}
	businessID, businessErr := tenant.ResolveBusinessID(ctx, user.BusinessID, user.UserID)
	if businessErr != nil {
		return nil, onekiterrors.PermissionDenied()
	}

	amount, amountErr := currency.AmountFromFloat64(req.GetAmount())
	if amountErr != nil {
		return nil, onekiterrors.New(http.StatusBadRequest, "Amount must have at most three decimal places")
	}
	id, createErr := a.Service.CashDrop(ctx, cashMovementInput(businessID, req.GetBranchId(), req.GetTerminalId(), req.GetSessionId(), user.UserID, amount, req.GetReason()))
	if createErr != nil {
		return nil, mapCashMovementError(createErr, "Failed to create cash drop")
	}

	return &poscashv1.CashDropResponse{MovementId: id, Message: "Cash drop recorded successfully"}, nil
}

func (a *CashAPI) CashPickup(ctx context.Context, req *poscashv1.CashPickupRequest) (*poscashv1.CashPickupResponse, error) {
	user, err := requireCashPermission(ctx, "pos:cash:pickup")
	if err != nil {
		return nil, err
	}
	businessID, businessErr := tenant.ResolveBusinessID(ctx, user.BusinessID, user.UserID)
	if businessErr != nil {
		return nil, onekiterrors.PermissionDenied()
	}

	amount, amountErr := currency.AmountFromFloat64(req.GetAmount())
	if amountErr != nil {
		return nil, onekiterrors.New(http.StatusBadRequest, "Amount must have at most three decimal places")
	}
	id, createErr := a.Service.CashPickup(ctx, cashMovementInput(businessID, req.GetBranchId(), req.GetTerminalId(), req.GetSessionId(), user.UserID, amount, req.GetReason()))
	if createErr != nil {
		return nil, mapCashMovementError(createErr, "Failed to create cash pickup")
	}

	return &poscashv1.CashPickupResponse{MovementId: id, Message: "Cash pickup recorded successfully"}, nil
}

func (a *CashAPI) CashAdjust(ctx context.Context, req *poscashv1.CashAdjustRequest) (*poscashv1.CashAdjustResponse, error) {
	user, err := requireCashPermission(ctx, "pos:cash:approve")
	if err != nil {
		return nil, err
	}
	businessID, businessErr := tenant.ResolveBusinessID(ctx, user.BusinessID, user.UserID)
	if businessErr != nil {
		return nil, onekiterrors.PermissionDenied()
	}
	if strings.TrimSpace(req.GetReason()) == "" {
		return nil, onekiterrors.New(http.StatusBadRequest, "reason is required for adjustments")
	}

	amount, amountErr := currency.AmountFromFloat64(req.GetAmount())
	if amountErr != nil {
		return nil, onekiterrors.New(http.StatusBadRequest, "Amount must have at most three decimal places")
	}
	input := cashMovementInput(businessID, req.GetBranchId(), req.GetTerminalId(), req.GetSessionId(), user.UserID, amount, req.GetReason())
	input.ApprovedBy = &user.UserID
	id, createErr := a.Service.CashAdjust(ctx, input)
	if createErr != nil {
		return nil, mapCashMovementError(createErr, "Failed to create cash adjustment")
	}

	return &poscashv1.CashAdjustResponse{MovementId: id, Message: "Cash adjustment recorded successfully"}, nil
}

func mapCashMovementError(err error, fallback string) error {
	switch {
	case errors.Is(err, domain.ErrInvalidEntry):
		return onekiterrors.New(http.StatusBadRequest, "Invalid register entry")
	case errors.Is(err, domain.ErrCurrencyNotAccepted):
		return onekiterrors.New(http.StatusBadRequest, "Currency not accepted at this location")
	case errors.Is(err, domain.ErrSameCurrency):
		return onekiterrors.New(http.StatusBadRequest, "A currency swap needs two different currencies")
	case errors.Is(err, domain.ErrTooManyDecimals):
		return onekiterrors.New(http.StatusBadRequest, "Amount has more decimals than its currency takes")
	case errors.Is(err, domain.ErrLocationNotFound):
		return onekiterrors.New(http.StatusNotFound, "Location not found")
	case errors.Is(err, domain.ErrTerminalNotFound):
		return onekiterrors.New(http.StatusNotFound, "Terminal not found")
	case errors.Is(err, domain.ErrSessionNotFound):
		return onekiterrors.New(http.StatusNotFound, "Session not found")
	case errors.Is(err, domain.ErrEntryNotFound):
		return onekiterrors.New(http.StatusNotFound, "Register entry not found")
	case errors.Is(err, domain.ErrCategoryNotFound):
		return onekiterrors.New(http.StatusBadRequest, "Expense category not found")
	case errors.Is(err, domain.ErrExpensesUnavailable):
		return onekiterrors.New(http.StatusConflict, "Expenses are not available at this till")
	case errors.Is(err, domain.ErrReceiptAttached):
		return onekiterrors.New(http.StatusConflict, "This entry already has a receipt photo")
	case errors.Is(err, domain.ErrCustomerNotFound):
		return onekiterrors.New(http.StatusNotFound, "Customer not found")
	case errors.Is(err, domain.ErrEntryNotApplied):
		return onekiterrors.New(http.StatusServiceUnavailable, "The entry is recorded but not yet applied to the customer; send it again")
	default:
		return onekiterrors.New(http.StatusInternalServerError, fallback)
	}
}

func requireCashPermission(ctx context.Context, permission string) (*authPkg.AuthUser, error) {
	device := authPkg.DeviceCtx(ctx)
	if device.User == nil || !authPkg.HasAppPermission(device.User, authorization.AppPOS, permission) || !authPkg.HasAnyAppScope(device.User, authorization.AppPOS) {
		return nil, onekiterrors.PermissionDenied()
	}
	return device.User, nil
}

func cashMovementInput(businessID, branchID, terminalID, sessionID, employeeID int64, amount currency.Amount, reason string) domain.CreateCashMovementInput {
	return domain.CreateCashMovementInput{
		BusinessID:       businessID,
		BranchID:         branchID,
		TerminalID:       ptrInt64(terminalID),
		SessionID:        sessionID,
		EmployeeID:       employeeID,
		RecordedByUserID: employeeID,
		Amount:           amount,
		Reason:           ptrString(reason),
	}
}

func cashMovementToProto(movement domain.CashMovement) *poscashv1.CashMovement {
	payload := &poscashv1.CashMovement{
		Id:               movement.ID,
		BusinessId:       movement.BusinessID,
		BranchId:         movement.BranchID,
		TerminalId:       movement.TerminalID,
		SessionId:        movement.SessionID,
		EmployeeId:       movement.EmployeeID,
		RecordedByUserId: movement.RecordedByUserID,
		PosUserId:        movement.PosUserID,
		ClientEntryId:    movement.ClientEntryID,
		SwapKey:          movement.SwapKey,
		Type:             movement.Type,
		CustomerId:       optionalID(movement.CustomerID),
		Amount:           movement.Amount.Float64(),
		Currency:         movement.Currency,
		MinorUnits:       int32(movement.MinorUnits),
		BaseCurrency:     movement.BaseCurrency,
		BaseMinorUnits:   int32(movement.BaseMinorUnits),
		PaymentMethod:    movement.PaymentMethod,
		CategoryId:       movement.CategoryID,
		FromPlace:        ptrString(movement.From.Kind),
		FromPlaceId:      movement.From.ID,
		ToPlace:          ptrString(movement.To.Kind),
		ToPlaceId:        movement.To.ID,
		ReferenceNumber:  movement.ReferenceNumber,
		ReceiptName:      movement.ReceiptName,
		AttachmentUrl:    movement.AttachmentURL,
		Description:      movement.Description,
		Reason:           movement.Reason,
		ReviewStatus:     movement.ReviewStatus,
		ApprovedBy:       movement.ApprovedBy,
		CreatedAt:        movement.CreatedAt.UTC().Format(time.RFC3339),
	}
	if movement.ExchangeRate != "" {
		rate := movement.ExchangeRate
		payload.ExchangeRate = &rate
	}
	if movement.ServerExchangeRate != "" {
		rate := movement.ServerExchangeRate
		payload.ServerExchangeRate = &rate
	}
	if movement.RateFlag != "" {
		flag := movement.RateFlag
		payload.RateFlag = &flag
	}
	if movement.BaseAmount != nil {
		base := movement.BaseAmount.Float64()
		payload.BaseAmount = &base
	}
	if movement.OccurredAt != nil {
		occurred := movement.OccurredAt.UTC().Format(time.RFC3339)
		payload.OccurredAt = &occurred
	}
	return payload
}

func ptrInt64(value int64) *int64 {
	if value == 0 {
		return nil
	}
	return &value
}

func ptrString(value string) *string {
	if value == "" {
		return nil
	}
	return &value
}

// optionalID is nil for zero, so an entry with no customer sends none.
func optionalID(id int64) *int64 {
	if id == 0 {
		return nil
	}
	return &id
}
