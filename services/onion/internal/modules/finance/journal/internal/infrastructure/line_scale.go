package infrastructure

import (
	"context"
	"database/sql"
	"errors"
	"fmt"
)

// ErrJournalKeepsTwoPlaces refuses a three place amount while the journal line
// columns still keep two. MySQL would round it into them with only a note,
// even in strict mode, so posting waits until the columns are widened.
var ErrJournalKeepsTwoPlaces = errors.New("journal lines keep two decimal places until migration_20261215_journal_three_decimals.sql runs")

// journalLinesTable is the table whose column scale requireThreePlaces checks.
const journalLinesTable = "finance_journal_lines"

// requireThreePlaces checks once per process that the line columns keep three
// decimal places. A negative answer is not remembered, so posting resumes as
// soon as the migration runs.
func (r *Repository) requireThreePlaces(ctx context.Context) error {
	if r.threePlaces.Load() {
		return nil
	}
	table := r.linesTable
	if table == "" {
		table = journalLinesTable
	}
	var scale sql.NullInt64
	if err := r.pool.QueryRowContext(ctx, `
		SELECT MIN(NUMERIC_SCALE) FROM information_schema.COLUMNS
		WHERE TABLE_SCHEMA = DATABASE() AND TABLE_NAME = ? AND COLUMN_NAME IN ('debit', 'credit')`, table).Scan(&scale); err != nil {
		return fmt.Errorf("read journal line scale: %w", err)
	}
	if !scale.Valid || scale.Int64 < 3 {
		return ErrJournalKeepsTwoPlaces
	}
	r.threePlaces.Store(true)
	return nil
}
