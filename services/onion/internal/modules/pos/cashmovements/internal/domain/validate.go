package domain

import (
	"fmt"
	"strings"
	"time"
)

// maxClockSkew is how far ahead of the server a device clock may run before an
// entry's occurred_at is refused.
const maxClockSkew = 10 * time.Minute

// ValidateCreateCashMovementInput returns an error when the input is malformed.
func ValidateCreateCashMovementInput(input CreateCashMovementInput, now time.Time) error {
	if input.BusinessID == 0 {
		return fmt.Errorf("business id is required")
	}
	if input.BranchID == 0 {
		return fmt.Errorf("branch id is required")
	}
	if input.SessionID == 0 {
		return fmt.Errorf("session id is required")
	}
	if input.EmployeeID == 0 {
		return fmt.Errorf("employee id is required")
	}
	if input.Amount <= 0 {
		return fmt.Errorf("amount must be positive")
	}
	if IsCustomerType(input.Type) != (input.CustomerID != 0) {
		return fmt.Errorf("a customer is required on, and only on, a customer payment or deposit")
	}
	if input.CustomerID < 0 {
		return fmt.Errorf("invalid customer id")
	}
	switch input.Type {
	case TypeDrop, TypeCashIn, TypeCashOut, TypeExpense, TypeCustomerPayment, TypeCustomerDeposit:
		if input.SwapKey != nil {
			return fmt.Errorf("only a currency swap carries a swap key")
		}
	case TypeSwapOut, TypeSwapIn:
		if input.SwapKey == nil {
			return fmt.Errorf("a currency swap leg needs its swap key")
		}
		if key := strings.TrimSpace(*input.SwapKey); len(key) < 8 || len(key) > 64 {
			return fmt.Errorf("swap key must be 8 to 64 characters")
		}
		if input.ClientEntryID != nil {
			return fmt.Errorf("a currency swap leg is keyed by its swap key, not a client entry id")
		}
	default:
		return fmt.Errorf("invalid cash movement type %q", input.Type)
	}
	if input.CategoryID != nil && input.Type != TypeExpense {
		return fmt.Errorf("only an expense carries a category")
	}
	if _, _, err := ResolvePlaces(input.Type, input.Source, input.PaymentMethod, input.SessionID, input.BranchID); err != nil {
		return err
	}
	// Card, Whish and OMT are taken only from customers: their entries go
	// from outside to outside, so the drawer, which is totalled by place,
	// never counts them. Every other entry moves cash.
	switch input.PaymentMethod {
	case PaymentMethodCash:
	case PaymentMethodCard, PaymentMethodWhish, PaymentMethodOMT:
		if !IsCustomerType(input.Type) {
			return fmt.Errorf("only a customer payment or deposit takes %s", input.PaymentMethod)
		}
	default:
		return fmt.Errorf("invalid payment method %q", input.PaymentMethod)
	}
	// Invoices are kept in cents, so a payment towards them carries at most
	// two decimals.
	if input.Type == TypeCustomerPayment && !input.Amount.Fits(2) {
		return fmt.Errorf("a customer payment carries at most two decimals")
	}
	if IsCustomerType(input.Type) && input.ClientEntryID == nil {
		return fmt.Errorf("a customer payment or deposit needs its client entry id")
	}
	if input.ClientEntryID != nil {
		id := strings.TrimSpace(*input.ClientEntryID)
		if len(id) < 8 || len(id) > 64 {
			return fmt.Errorf("client entry id must be 8 to 64 characters")
		}
	}
	if input.OccurredAt != nil && input.OccurredAt.After(now.Add(maxClockSkew)) {
		return fmt.Errorf("occurred_at is in the future")
	}
	return nil
}

// NormalizeCurrency returns an ISO-style code in upper case, or an error when
// the value is not 3 letters.
func NormalizeCurrency(value string) (string, error) {
	code := strings.ToUpper(strings.TrimSpace(value))
	if code == "" {
		return "", nil
	}
	if len(code) != 3 {
		return "", fmt.Errorf("invalid currency %q", value)
	}
	for _, r := range code {
		if r < 'A' || r > 'Z' {
			return "", fmt.Errorf("invalid currency %q", value)
		}
	}
	return code, nil
}
