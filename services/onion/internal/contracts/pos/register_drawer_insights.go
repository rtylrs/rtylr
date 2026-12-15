package pos

import "github.com/voxire/onion/internal/platform/currency"

// RegisterDrawerCountRow is one counted session-close difference in one currency.
type RegisterDrawerCountRow struct {
	SessionID        int64
	PosUserID        int64
	PosUserAccountID int64
	PosUserName      string
	StaffID          int64
	Currency         string
	Difference       currency.Amount
}

// RegisterDrawerCountsResult holds counted session-close differences and counts
// of sessions or currencies excluded because they are still open or uncounted.
type RegisterDrawerCountsResult struct {
	Rows                           []RegisterDrawerCountRow
	OpenSessionsExcluded           int64
	UncountedSessionsExcluded      int64
	UncountedCurrencyCountsSkipped int64
}
