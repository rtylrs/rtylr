package domain

import (
	"fmt"
	"strings"
	"unicode/utf8"

	"github.com/voxire/onion/internal/platform/poshistory"
)

// ValidateOrderInput returns an error if the order input is structurally invalid.
func ValidateOrderInput(input OrderInput) error {
	if len(input.Items) == 0 {
		return fmt.Errorf("order must have at least one item")
	}
	for i, item := range input.Items {
		if item.Name == "" {
			return fmt.Errorf("item[%d]: name is required", i)
		}
		if item.Quantity <= 0 {
			return fmt.Errorf("item[%d]: quantity must be positive", i)
		}
		if item.UnitPrice < 0 {
			return fmt.Errorf("item[%d]: unit price cannot be negative", i)
		}
	}
	return nil
}

// ValidateRefundInput returns an error if the refund input is invalid.
func ValidateRefundInput(input RefundInput) error {
	if input.OrderID == 0 {
		return fmt.Errorf("order id is required")
	}
	if input.Amount <= 0 {
		return fmt.Errorf("refund amount must be positive")
	}
	return nil
}

// ValidateDiscountInput returns an error if the discount input is invalid.
func ValidateDiscountInput(input DiscountInput) error {
	if input.OrderID == 0 {
		return fmt.Errorf("order id is required")
	}
	if input.DiscountValue < 0 {
		return fmt.Errorf("discount value cannot be negative")
	}
	if input.DiscountType == "" {
		return fmt.Errorf("discount type is required")
	}
	if input.DiscountType != "fixed" && input.DiscountType != "percentage" && input.DiscountType != "percent" && input.DiscountType != "pct" {
		return fmt.Errorf("discount type must be fixed or percentage")
	}
	return nil
}

// The longest reason and note an order change keeps, in characters: the
// History's reason and note columns.
const (
	MaxReasonLength = 255
	MaxNoteLength   = 1000
)

// ReasonError is a reason or note an order change was refused for.
type ReasonError struct {
	Message string
}

func (e *ReasonError) Error() string {
	return e.Message
}

// CleanReason trims the reason a void, refund or discount was given and the
// note that came with it, checks them, and returns the text to keep. Callers
// store what it returns: a padded reason could pass the check and still be too
// long for the History's column, which would lose the line. Other, picked when no reason on the owner's
// list fits, needs a note to say what happened. An empty reason is not
// refused here: each contract says whether its action needs a reason (the
// discount contract does), and the compat void routes pass on whatever
// reason they were given, which may be blank.
func CleanReason(reason, note string) (cleanReason, cleanNote string, err error) {
	reason, note = strings.TrimSpace(reason), strings.TrimSpace(note)
	switch {
	case utf8.RuneCountInString(reason) > MaxReasonLength:
		return "", "", &ReasonError{Message: "A reason is at most 255 characters"}
	case utf8.RuneCountInString(note) > MaxNoteLength:
		return "", "", &ReasonError{Message: "A note is at most 1000 characters"}
	case reason == poshistory.ReasonOther && note == "":
		return "", "", &ReasonError{Message: "A note is required when the reason is Other"}
	}
	return reason, note, nil
}
