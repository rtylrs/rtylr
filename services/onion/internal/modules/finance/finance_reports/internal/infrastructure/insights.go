package infrastructure

import (
	"context"
	"database/sql"
	"fmt"
	"time"

	financecontract "github.com/voxire/onion/internal/contracts/finance"
	"github.com/voxire/onion/internal/modules/finance/finance_reports/internal/infrastructure/persistence/sqlc"
	"github.com/voxire/onion/internal/platform/sqlutil"
)

// The reads below serve Insights reports. Each returns minor units keyed the
// way Insights charts them, so Insights never reads finance tables itself.

// InsightsPaidInvoicesByDay returns paid invoice totals keyed by reporting
// date (YYYY-MM-DD).
func (r *Repository) InsightsPaidInvoicesByDay(ctx context.Context, businessID int64, from, to time.Time) (map[string]int64, error) {
	rows, err := r.queries.InsightsPaidInvoicesByDay(ctx, sqlc.InsightsPaidInvoicesByDayParams{
		BusinessID: businessID,
		DateFrom:   sql.NullTime{Time: from, Valid: true},
		DateTo:     sql.NullTime{Time: to, Valid: true},
	})
	if err != nil {
		return nil, err
	}
	out := make(map[string]int64, len(rows))
	for _, row := range rows {
		if row.Day.Valid {
			out[row.Day.Time.Format(time.DateOnly)] = sqlutil.DecimalToMinorUnits(row.Amount)
		}
	}
	return out, nil
}

// InsightsExpensesByDay returns approved expense totals keyed by expense date.
func (r *Repository) InsightsExpensesByDay(ctx context.Context, businessID int64, from, to time.Time) (map[string]int64, error) {
	rows, err := r.queries.InsightsExpensesByDay(ctx, sqlc.InsightsExpensesByDayParams{BusinessID: businessID, DateFrom: from, DateTo: to})
	if err != nil {
		return nil, err
	}
	out := make(map[string]int64, len(rows))
	for _, row := range rows {
		out[row.Day.Format(time.DateOnly)] = sqlutil.DecimalToMinorUnits(row.Amount)
	}
	return out, nil
}

// CashFlowByDay returns one entry per calendar day from from to to, with zeros
// on days without money in or out. The Finance cash flow screen and Insights
// both read it, so they show the same figures.
func (r *Repository) CashFlowByDay(ctx context.Context, businessID int64, from, to time.Time) ([]financecontract.CashFlowDay, error) {
	inflow, err := r.InsightsPaidInvoicesByDay(ctx, businessID, from, to)
	if err != nil {
		return nil, fmt.Errorf("paid invoices by day: %w", err)
	}
	outflow, err := r.InsightsExpensesByDay(ctx, businessID, from, to)
	if err != nil {
		return nil, fmt.Errorf("expenses by day: %w", err)
	}
	days := make([]financecontract.CashFlowDay, 0)
	for d := from; !d.After(to); d = d.AddDate(0, 0, 1) {
		key := d.Format(time.DateOnly)
		days = append(days, financecontract.CashFlowDay{Date: key, InflowMinorUnits: inflow[key], OutflowMinorUnits: outflow[key]})
	}
	return days, nil
}

// InsightsExpensesByCategory returns approved expense totals per category,
// largest first.
func (r *Repository) InsightsExpensesByCategory(ctx context.Context, businessID int64, from, to time.Time) ([]financecontract.ExpenseCategoryTotal, error) {
	rows, err := r.queries.InsightsExpensesByCategory(ctx, sqlc.InsightsExpensesByCategoryParams{BusinessID: businessID, DateFrom: from, DateTo: to})
	if err != nil {
		return nil, err
	}
	out := make([]financecontract.ExpenseCategoryTotal, 0, len(rows))
	for _, row := range rows {
		out = append(out, financecontract.ExpenseCategoryTotal{
			CategoryID:       row.CatID,
			CategoryName:     row.CatName,
			AmountMinorUnits: sqlutil.DecimalToMinorUnits(row.Amount),
		})
	}
	return out, nil
}

// InsightsInvoiceAging returns outstanding invoices from the last 12 months
// grouped by due-date age. Buckets with no invoices are omitted.
func (r *Repository) InsightsInvoiceAging(ctx context.Context, businessID int64) ([]financecontract.InvoiceAgingBucket, error) {
	rows, err := r.queries.InsightsInvoiceAging(ctx, businessID)
	if err != nil {
		return nil, err
	}
	out := make([]financecontract.InvoiceAgingBucket, 0, len(rows))
	for _, row := range rows {
		out = append(out, financecontract.InvoiceAgingBucket{
			Bucket:           row.Bucket,
			InvoiceCount:     row.InvoiceCount,
			AmountMinorUnits: sqlutil.DecimalToMinorUnits(row.AmountDue),
		})
	}
	return out, nil
}

// InsightsInvoiceRevenue sums paid invoices by reporting date.
func (r *Repository) InsightsInvoiceRevenue(ctx context.Context, businessID int64, from, to time.Time) (int64, error) {
	total, err := r.queries.SumInsightsInvoiceRevenue(ctx, sqlc.SumInsightsInvoiceRevenueParams{
		BusinessID: businessID,
		DateFrom:   sql.NullTime{Time: from, Valid: true},
		DateTo:     sql.NullTime{Time: to, Valid: true},
	})
	if err != nil {
		return 0, err
	}
	return sqlutil.DecimalToMinorUnits(total), nil
}

// InsightsLastChange returns the latest update to an invoice or expense.
func (r *Repository) InsightsLastChange(ctx context.Context, businessID int64) (time.Time, error) {
	return r.queries.InsightsFinanceLastChange(ctx, sqlc.InsightsFinanceLastChangeParams{BusinessID: businessID})
}

// InsightsProjectInvoices totals the invoices tagged with one Work project.
// Amounts are summed across currencies, like the overview's invoice cards.
func (r *Repository) InsightsProjectInvoices(ctx context.Context, businessID, projectID int64) (financecontract.ProjectInvoiceTotals, error) {
	row, err := r.queries.InsightsProjectInvoiceTotals(ctx, sqlc.InsightsProjectInvoiceTotalsParams{
		BusinessID: businessID,
		ProjectID:  sql.NullInt64{Int64: projectID, Valid: true},
	})
	if err != nil {
		return financecontract.ProjectInvoiceTotals{}, err
	}
	return financecontract.ProjectInvoiceTotals{
		InvoiceCount: row.InvoiceCount,
		Invoiced:     sqlutil.DecimalToMinorUnits(row.Invoiced),
		Paid:         sqlutil.DecimalToMinorUnits(row.Paid),
		Outstanding:  sqlutil.DecimalToMinorUnits(row.Outstanding),
		Overdue:      sqlutil.DecimalToMinorUnits(row.Overdue),
		OverdueCount: row.OverdueCount,
	}, nil
}
