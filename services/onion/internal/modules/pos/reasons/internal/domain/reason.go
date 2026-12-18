// Package domain holds the reason lists a cashier picks from when voiding,
// refunding or discounting an order, or moving cash at the Register.
package domain

import (
	"errors"
	"strings"
	"unicode/utf8"

	"github.com/voxire/onion/internal/platform/poshistory"
)

// The kinds of action a list is for.
const (
	KindVoid     = "void"
	KindRefund   = "refund"
	KindDiscount = "discount"
	// KindCash is for cash put in or taken out at the Register.
	KindCash = "cash"
)

// MaxReasons is the most reasons one list may hold, so every list is read
// whole without paging.
const MaxReasons = 50

// MaxLabelLength is the longest reason an owner may write, in characters.
const MaxLabelLength = 120

var (
	ErrUnknownKind     = errors.New("unknown reason list")
	ErrTooManyReasons  = errors.New("a reason list holds at most 50 reasons")
	ErrReasonShape     = errors.New("each reason needs a built-in code or a label, not both")
	ErrUnknownCode     = errors.New("that built-in reason does not belong to this list")
	ErrLabelLength     = errors.New("a reason is at most 120 characters")
	ErrDuplicateReason = errors.New("a reason appears twice in the list")
	ErrVersionConflict = errors.New("the reasons were saved by someone else since they were opened")
	ErrReservedReason  = errors.New("other is always offered and needs no entry")
)

// builtIn is each list's reasons before the owner first saves it, in order.
// The till shows them in the cashier's language, from their codes.
var builtIn = map[string][]string{
	KindVoid:     {"entered_by_mistake", "customer_changed_mind", "customer_left", "kitchen_problem"},
	KindRefund:   {"customer_complaint", "wrong_item", "quality_issue", "service_delay", "manager_decision"},
	KindDiscount: {"regular_customer", "service_recovery", "promotion", "manager_offer"},
	KindCash:     {"small_purchase", "delivery_cost", "change_for_till", "count_correction"},
}

// Reason is one reason: a built-in code, or the owner's own label.
type Reason struct {
	Code  string
	Label string
}

// List is the reasons offered for one kind of action. Version 0 means the
// owner never saved it, so the built-in reasons are offered.
type List struct {
	Kind    string
	Version int64
	Reasons []Reason
}

// SaveInput is a whole list saved as its next version.
type SaveInput struct {
	BusinessID  int64
	UserID      int64
	Kind        string
	BaseVersion int64
	Reasons     []Reason
}

// KnownKind says whether a list exists for kind.
func KnownKind(kind string) bool {
	_, ok := builtIn[kind]
	return ok
}

// BuiltIn is every built-in reason code of kind, in order.
func BuiltIn(kind string) []string {
	return append([]string(nil), builtIn[kind]...)
}

// Defaults is kind's list before the owner first saves it.
func Defaults(kind string) List {
	codes := builtIn[kind]
	reasons := make([]Reason, 0, len(codes))
	for _, code := range codes {
		reasons = append(reasons, Reason{Code: code})
	}
	return List{Kind: kind, Reasons: reasons}
}

// Normalize checks a list about to be saved and returns it with each label
// trimmed. A built-in reason must belong to the list, and no reason may
// appear twice; labels compare without case.
func Normalize(kind string, reasons []Reason) ([]Reason, error) {
	codes, ok := builtIn[kind]
	if !ok {
		return nil, ErrUnknownKind
	}
	if len(reasons) > MaxReasons {
		return nil, ErrTooManyReasons
	}
	allowed := make(map[string]bool, len(codes))
	for _, code := range codes {
		allowed[code] = true
	}
	seen := make(map[string]bool, len(reasons))
	out := make([]Reason, 0, len(reasons))
	for _, r := range reasons {
		code := strings.TrimSpace(r.Code)
		label := strings.TrimSpace(r.Label)
		if (code == "") == (label == "") {
			return nil, ErrReasonShape
		}
		key := "code:" + code
		if code != "" {
			if !allowed[code] {
				return nil, ErrUnknownCode
			}
		} else {
			if utf8.RuneCountInString(label) > MaxLabelLength {
				return nil, ErrLabelLength
			}
			if strings.EqualFold(label, poshistory.ReasonOther) {
				return nil, ErrReservedReason
			}
			key = "label:" + strings.ToLower(label)
		}
		if seen[key] {
			return nil, ErrDuplicateReason
		}
		seen[key] = true
		out = append(out, Reason{Code: code, Label: label})
	}
	return out, nil
}
