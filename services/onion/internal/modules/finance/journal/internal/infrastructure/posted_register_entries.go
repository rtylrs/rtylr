package infrastructure

import (
	"context"
	"strings"

	"github.com/voxire/onion/internal/modules/finance/journal/internal/domain"
)

// PostedRegisterEntries reports which of the business's Register entries
// already have a journal entry.
func (r *Repository) PostedRegisterEntries(ctx context.Context, businessID int64, entryIDs []int64) (map[int64]bool, error) {
	posted := make(map[int64]bool, len(entryIDs))
	if len(entryIDs) == 0 {
		return posted, nil
	}
	args := make([]any, 0, len(entryIDs)+2)
	args = append(args, businessID, domain.SourceRegisterEntry)
	for _, id := range entryIDs {
		args = append(args, id)
	}
	rows, err := r.pool.QueryContext(ctx, `
		SELECT source_id FROM finance_journal_entries
		WHERE business_id = ? AND source_type = ?
		  AND source_id IN (?`+strings.Repeat(", ?", len(entryIDs)-1)+`)`, args...)
	if err != nil {
		return nil, err
	}
	defer func() { _ = rows.Close() }()
	for rows.Next() {
		var id int64
		if err := rows.Scan(&id); err != nil {
			return nil, err
		}
		posted[id] = true
	}
	return posted, rows.Err()
}
