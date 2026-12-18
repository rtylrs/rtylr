package pos

import (
	"context"
	"time"
)

// RegisterExpenseReviewedType is the fact Finance publishes when a manager
// confirms or corrects an expense paid at the till. Finance also delivers the
// review itself right after it commits; the fact is the backup.
const RegisterExpenseReviewedType = "finance_register_expense_reviewed"

// RegisterExpenseSubjectType names the subject of a
// RegisterExpenseReviewedType fact. The subject id is the expense's id.
const RegisterExpenseSubjectType = "finance_expense"

// RegisterExpenseState is an expense paid at the till, before or after a
// review. What was paid is not here: a review never changes it.
type RegisterExpenseState struct {
	// BaseAmount is the expense's value in BaseCurrency, the business's own
	// currency, as an exact decimal string. Both are empty while it has none.
	BaseAmount   string `json:"base_amount,omitempty"`
	BaseCurrency string `json:"base_currency,omitempty"`
	// ExchangeRate is how much of the currency paid one unit of BaseCurrency
	// buys. Empty for an expense paid in BaseCurrency.
	ExchangeRate string `json:"exchange_rate,omitempty"`
	// CategoryID is zero for an expense with no category.
	CategoryID   int64  `json:"category_id,omitempty"`
	CategoryName string `json:"category_name,omitempty"`
	Description  string `json:"description,omitempty"`
	Vendor       string `json:"vendor,omitempty"`
	Reference    string `json:"reference,omitempty"`
	ReviewStatus string `json:"review_status"`
}

// RegisterExpenseReview is one review of an expense paid at the till, and the
// payload of its fact. Version counts the expense's reviews from 1.
type RegisterExpenseReview struct {
	ExpenseID    int64                `json:"expense_id"`
	EntryID      int64                `json:"entry_id"`
	Version      int32                `json:"version"`
	ReviewedBy   int64                `json:"reviewed_by"`
	ReviewerName string               `json:"reviewer_name,omitempty"`
	ReviewedAt   time.Time            `json:"reviewed_at"`
	Reason       string               `json:"reason,omitempty"`
	Before       RegisterExpenseState `json:"before"`
	After        RegisterExpenseState `json:"after"`
}

// ReviewedRegisterEntry is what Finance shows of the Register entry behind an
// expense, and the version of the last review that entry has.
type ReviewedRegisterEntry struct {
	ReviewVersion int32
	LocationName  string
	// CashierID is the account of the employee who recorded the entry.
	// CashierName is empty when the location's staff list does not have them.
	CashierID   int64
	CashierName string
}

// RegisterExpenseReviews takes a manager's review of a till expense back to
// the Register entry it came from. The POS implements it.
type RegisterExpenseReviews interface {
	// ReviewedEntry reads the business's Register entry, and reports whether
	// it exists.
	ReviewedEntry(ctx context.Context, businessID, entryID int64) (ReviewedRegisterEntry, bool, error)
	// ApplyExpenseReview records the review in the POS History, once per
	// version, then updates the entry unless it already has this review or a
	// later one. It is idempotent. Reviews are applied in version order.
	ApplyExpenseReview(ctx context.Context, businessID int64, review RegisterExpenseReview) error
}
