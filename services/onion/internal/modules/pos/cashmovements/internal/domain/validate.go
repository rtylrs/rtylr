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
	switch input.Type {
	case TypeDrop, TypeCashIn, TypeCashOut, TypeExpense:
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
	if _, _, err := ResolvePlaces(input.Type, input.Source, input.SessionID, input.BranchID); err != nil {
		return err
	}
	// Card, Whish and OMT leave the drawer alone, and nothing that totals the
	// drawer filters on the method yet, so only cash is accepted for now.
	if input.PaymentMethod != PaymentMethodCash {
		return fmt.Errorf("invalid payment method %q", input.PaymentMethod)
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
