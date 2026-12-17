package infrastructure

import (
	"context"
	"database/sql"
	"errors"
	"fmt"
	"strconv"
	"strings"
	"time"

	"github.com/go-sql-driver/mysql"

	"github.com/voxire/onion/internal/modules/finance/expenses/internal/domain"
	"github.com/voxire/onion/internal/modules/finance/expenses/internal/infrastructure/persistence/sqlc"
	"github.com/voxire/onion/internal/platform/currency"
	"github.com/voxire/onion/internal/platform/logger"
	"github.com/voxire/onion/internal/platform/sqlutil"
)

type Repository struct {
	queries *sqlc.Queries
	pool    *sql.DB
}

func NewRepository(db *sql.DB) *Repository {
	pool := db

	return &Repository{
		queries: sqlc.New(pool),
		pool:    pool,
	}
}

func (r *Repository) List(ctx context.Context, businessID int64) ([]domain.Expense, error) {
	rows, err := r.queries.ListExpenses(ctx, businessID)
	if err != nil {
		logger.Ctx(ctx).Error("Failed to list expenses", logger.Error(err))
		return nil, err
	}

	expenses := make([]domain.Expense, 0, len(rows))
	for _, row := range rows {
		expenses = append(expenses, expenseFromRow(row))
	}
	return expenses, nil
}

// ListPaginated returns a single page of expenses for the business, ordered by
// expense date. Limit and offset are applied as-is; callers clamp them.
func (r *Repository) ListPaginated(ctx context.Context, businessID int64, limit, offset int32) ([]domain.Expense, error) {
	rows, err := r.queries.ListExpensesPaginated(ctx, sqlc.ListExpensesPaginatedParams{
		BusinessID: businessID,
		Limit:      limit,
		Offset:     offset,
	})
	if err != nil {
		logger.Ctx(ctx).Error("Failed to list expenses page", logger.Error(err))
		return nil, err
	}

	expenses := make([]domain.Expense, 0, len(rows))
	for _, row := range rows {
		expenses = append(expenses, expenseFromRow(row))
	}
	return expenses, nil
}

func (r *Repository) GetByID(ctx context.Context, businessID, id int64) (domain.Expense, error) {
	row, err := r.queries.GetExpenseByID(ctx, sqlc.GetExpenseByIDParams{
		ID:         id,
		BusinessID: businessID,
	})
	if err != nil {
		if errors.Is(err, sql.ErrNoRows) {
			return domain.Expense{}, domain.ErrExpenseNotFound
		}
		return domain.Expense{}, err
	}
	return expenseFromRow(row), nil
}

func (r *Repository) Create(ctx context.Context, input domain.ExpenseInput) (int64, error) {
	businessID := input.BusinessID
	if businessID == 0 {
		businessID = input.OwnerID
	}

	result, err := r.queries.CreateExpense(ctx, sqlc.CreateExpenseParams{
		OwnerID:         input.OwnerID,
		BusinessID:      businessID,
		CategoryID:      nullableInt64Ptr(input.CategoryID),
		Amount:          fmtAmount(input.Amount, input.Currency),
		Currency:        nullableString(input.Currency),
		Description:     input.Description,
		Vendor:          nullableString(input.Vendor),
		PaymentMethod:   sqlc.NullFinanceExpensesPaymentMethod{FinanceExpensesPaymentMethod: sqlc.FinanceExpensesPaymentMethod(input.PaymentMethod), Valid: input.PaymentMethod != ""},
		ReceiptUrl:      nullableString(input.ReceiptURL),
		IsTaxDeductible: sql.NullBool{Bool: input.IsTaxDeductible, Valid: true},
		TaxAmount:       nullableString(fmtAmount(input.TaxAmount, input.Currency)),
		Notes:           nullableString(input.Notes),
		ExpenseDate:     input.ExpenseDate,
	})
	if err != nil {
		logger.Ctx(ctx).Error("Failed to create expense", logger.Error(err))
		return 0, err
	}
	return result.LastInsertId()
}

func (r *Repository) Update(ctx context.Context, input domain.ExpenseUpdateInput) error {
	current, err := r.GetByID(ctx, input.BusinessID, input.ID)
	if err != nil {
		return err
	}
	if current.FromRegister() {
		return domain.ErrRegisterExpenseNeedsReview
	}
	if current.Status == "approved" {
		return domain.ErrApprovedExpenseImmutable
	}

	result, err := r.queries.UpdateExpense(ctx, sqlc.UpdateExpenseParams{
		CategoryID:      nullableInt64Ptr(input.CategoryID),
		Amount:          fmtAmount(input.Amount, input.Currency),
		Currency:        nullableString(input.Currency),
		Description:     input.Description,
		Vendor:          nullableString(input.Vendor),
		PaymentMethod:   sqlc.NullFinanceExpensesPaymentMethod{FinanceExpensesPaymentMethod: sqlc.FinanceExpensesPaymentMethod(input.PaymentMethod), Valid: input.PaymentMethod != ""},
		ReceiptUrl:      nullableString(input.ReceiptURL),
		IsTaxDeductible: sql.NullBool{Bool: input.IsTaxDeductible, Valid: true},
		TaxAmount:       nullableString(fmtAmount(input.TaxAmount, input.Currency)),
		Notes:           nullableString(input.Notes),
		ExpenseDate:     input.ExpenseDate,
		ID:              input.ID,
		BusinessID:      input.BusinessID,
	})
	if err != nil {
		logger.Ctx(ctx).Error("Failed to update expense", logger.Error(err))
		return err
	}
	rows, err := result.RowsAffected()
	if err != nil {
		return err
	}
	if rows == 0 {
		// MySQL counts changed rows, so saving an unchanged expense also
		// reports 0. Re-read to tell that apart from a concurrent approval
		// or delete.
		after, err := r.GetByID(ctx, input.BusinessID, input.ID)
		if err != nil {
			return err
		}
		if after.Status == "approved" {
			return domain.ErrApprovedExpenseImmutable
		}
	}
	return nil
}

func (r *Repository) Delete(ctx context.Context, businessID, id int64) error {
	current, err := r.GetByID(ctx, businessID, id)
	if err != nil {
		return err
	}
	// Checked before the status: a till expense counts as approved from the
	// start, and that is not why it stays.
	if current.SourceType != "" {
		return domain.ErrRegisterExpenseKept
	}
	if current.Status == "approved" {
		return domain.ErrApprovedExpenseImmutable
	}

	result, err := r.queries.DeleteExpense(ctx, sqlc.DeleteExpenseParams{
		ID:         id,
		BusinessID: businessID,
	})
	if err != nil {
		logger.Ctx(ctx).Error("Failed to delete expense", logger.Error(err))
		return err
	}
	rows, err := result.RowsAffected()
	if err != nil {
		return err
	}
	if rows == 0 {
		return domain.ErrExpenseNotFound
	}
	return nil
}

func (r *Repository) UpdateStatus(ctx context.Context, businessID, id int64, status string) error {
	current, err := r.GetByID(ctx, businessID, id)
	if err != nil {
		return err
	}
	if err := domain.ValidateExpenseStatusTransition(current.Status, status); err != nil {
		return err
	}

	result, err := r.queries.UpdateExpenseStatus(ctx, sqlc.UpdateExpenseStatusParams{
		Status:        sql.NullString{String: status, Valid: true},
		ID:            id,
		BusinessID:    businessID,
		CurrentStatus: sql.NullString{String: current.Status, Valid: true},
	})
	if err != nil {
		logger.Ctx(ctx).Error("Failed to update expense status", logger.Error(err))
		return err
	}
	rows, err := result.RowsAffected()
	if err != nil {
		return err
	}
	if rows == 0 {
		return domain.ErrExpenseNotFound
	}
	return nil
}

func (r *Repository) ListCategories(ctx context.Context, businessID int64) ([]domain.ExpenseCategory, error) {
	rows, err := r.queries.ListExpenseCategories(ctx, businessID)
	if err != nil {
		logger.Ctx(ctx).Error("Failed to list expense categories", logger.Error(err))
		return nil, err
	}

	cats := make([]domain.ExpenseCategory, 0, len(rows))
	for _, row := range rows {
		cats = append(cats, categoryFromRow(row.ID, row.OwnerID, row.BusinessID, row.Name, row.Color, row.CreatedAt))
	}
	return cats, nil
}

// ListCategoryPicks returns a page of the business's categories by name, and
// whether more follow.
func (r *Repository) ListCategoryPicks(ctx context.Context, businessID int64, limit, offset int) ([]domain.CategoryPick, bool, error) {
	rows, err := r.queries.ListExpenseCategoriesPage(ctx, sqlc.ListExpenseCategoriesPageParams{
		BusinessID: businessID,
		Limit:      int32(limit + 1), // #nosec G115 -- the application caps the page size.
		Offset:     int32(offset),    // #nosec G115 -- the application caps the page so the offset fits int32.
	})
	if err != nil {
		logger.Ctx(ctx).Error("Failed to list expense categories for the register", logger.Error(err))
		return nil, false, err
	}
	picks := make([]domain.CategoryPick, 0, len(rows))
	for _, row := range rows {
		picks = append(picks, domain.CategoryPick{ID: row.ID, Name: row.Name, Color: row.Color.String})
	}
	hasMore := len(picks) > limit
	if hasMore {
		picks = picks[:limit]
	}
	return picks, hasMore, nil
}

// GetCategoryByID returns the business's category with the given id, or
// domain.ErrCategoryNotFound.
func (r *Repository) GetCategoryByID(ctx context.Context, businessID, id int64) (domain.ExpenseCategory, error) {
	row, err := r.queries.GetExpenseCategoryByID(ctx, sqlc.GetExpenseCategoryByIDParams{ID: id, BusinessID: businessID})
	if err != nil {
		if errors.Is(err, sql.ErrNoRows) {
			return domain.ExpenseCategory{}, domain.ErrCategoryNotFound
		}
		return domain.ExpenseCategory{}, err
	}
	return categoryFromRow(row.ID, row.OwnerID, row.BusinessID, row.Name, row.Color, row.CreatedAt), nil
}

// FindCategoryByName returns the business's category whose name matches,
// ignoring case, or domain.ErrCategoryNotFound.
func (r *Repository) FindCategoryByName(ctx context.Context, businessID int64, name string) (domain.ExpenseCategory, error) {
	row, err := r.queries.FindExpenseCategoryByName(ctx, sqlc.FindExpenseCategoryByNameParams{BusinessID: businessID, Name: name})
	if err != nil {
		if errors.Is(err, sql.ErrNoRows) {
			return domain.ExpenseCategory{}, domain.ErrCategoryNotFound
		}
		return domain.ExpenseCategory{}, err
	}
	return categoryFromRow(row.ID, row.OwnerID, row.BusinessID, row.Name, row.Color, row.CreatedAt), nil
}

func (r *Repository) CreateCategory(ctx context.Context, input domain.ExpenseCategoryInput) (int64, error) {
	result, err := r.queries.CreateExpenseCategory(ctx, sqlc.CreateExpenseCategoryParams{
		OwnerID:    input.OwnerID,
		BusinessID: input.BusinessID,
		Name:       input.Name,
		Color:      nullableString(input.Color),
	})
	if isDuplicateEntry(err) {
		// Another request created the same name between the service's lookup
		// and this insert. The unique key turned that race into this error.
		return 0, domain.ErrCategoryNameTaken
	}
	if err != nil {
		logger.Ctx(ctx).Error("Failed to create expense category", logger.Error(err))
		return 0, err
	}
	return result.LastInsertId()
}

// isDuplicateEntry reports a unique-key violation (MySQL error 1062).
func isDuplicateEntry(err error) bool {
	var mysqlErr *mysql.MySQLError
	return errors.As(err, &mysqlErr) && mysqlErr.Number == 1062
}

func (r *Repository) UpdateCategory(ctx context.Context, businessID, id int64, input domain.ExpenseCategoryInput) error {
	err := r.queries.UpdateExpenseCategory(ctx, sqlc.UpdateExpenseCategoryParams{
		Name:       input.Name,
		Color:      nullableString(input.Color),
		ID:         id,
		BusinessID: businessID,
	})
	if isDuplicateEntry(err) {
		return domain.ErrCategoryNameTaken
	}
	if err != nil {
		logger.Ctx(ctx).Error("Failed to update expense category", logger.Error(err))
	}
	return err
}

// CountExpensesInCategory counts every expense filed under the category,
// whatever its status.
func (r *Repository) CountExpensesInCategory(ctx context.Context, businessID, id int64) (int64, error) {
	return r.queries.CountExpensesInCategory(ctx, sqlc.CountExpensesInCategoryParams{
		BusinessID: businessID,
		CategoryID: sql.NullInt64{Int64: id, Valid: true},
	})
}

func (r *Repository) DeleteCategory(ctx context.Context, businessID, id int64) error {
	result, err := r.queries.DeleteExpenseCategory(ctx, sqlc.DeleteExpenseCategoryParams{ID: id, BusinessID: businessID})
	if err != nil {
		logger.Ctx(ctx).Error("Failed to delete expense category", logger.Error(err))
		return err
	}
	rows, err := result.RowsAffected()
	if err != nil {
		return err
	}
	if rows == 0 {
		return domain.ErrCategoryNotFound
	}
	return nil
}

// SumByOwner returns the total expense amount for the given business, regardless
// of category or date.
func (r *Repository) SumByOwner(ctx context.Context, businessID int64) (float64, error) {
	total, err := r.queries.SumExpensesByBusiness(ctx, businessID)
	if err != nil {
		logger.Ctx(ctx).Error("Failed to sum expenses", logger.Error(err))
		return 0, err
	}
	return interfaceToFloat(total), nil
}

func interfaceToFloat(v interface{}) float64 {
	switch val := v.(type) {
	case float64:
		return val
	case int64:
		return float64(val)
	case []byte:
		return sqlutil.ParseDecimal(string(val))
	case string:
		return sqlutil.ParseDecimal(val)
	default:
		return 0
	}
}

func (r *Repository) CountByCategory(ctx context.Context, businessID int64) (map[string]int64, error) {
	rows, err := r.queries.CountExpensesByCategory(ctx, businessID)
	if err != nil {
		logger.Ctx(ctx).Error("Failed to count expenses by category", logger.Error(err))
		return nil, err
	}

	counts := make(map[string]int64, len(rows))
	for _, row := range rows {
		var key string
		switch value := row.CategoryKey.(type) {
		case []byte:
			key = string(value)
		case string:
			key = value
		default:
			key = fmt.Sprint(value)
		}
		counts[key] = row.Cnt
	}
	return counts, nil
}

// ---------------------------------------------------------------------------
// Mapping helpers
// ---------------------------------------------------------------------------

func expenseFromRow(row sqlc.FinanceExpense) domain.Expense {
	e := domain.Expense{
		ID:              row.ID,
		OwnerID:         row.OwnerID,
		BusinessID:      row.BusinessID,
		Amount:          parseFloat(row.Amount),
		Currency:        nullStr(row.Currency),
		Description:     row.Description,
		Vendor:          nullStr(row.Vendor),
		PaymentMethod:   nullEnumStr(row.PaymentMethod.FinanceExpensesPaymentMethod, row.PaymentMethod.Valid, "cash"),
		ReceiptURL:      nullStr(row.ReceiptUrl),
		IsTaxDeductible: nullBool(row.IsTaxDeductible),
		TaxAmount:       parseFloatNull(row.TaxAmount),
		Notes:           nullStr(row.Notes),
		ExpenseDate:     row.ExpenseDate,
		Status:          nullStr(row.Status),
		CreatedAt:       nullTime(row.CreatedAt),
		UpdatedAt:       nullTime(row.UpdatedAt),

		Reference:        nullStr(row.Reference),
		SourceType:       nullStr(row.SourceType),
		ReviewStatus:     row.ReviewStatus,
		OriginalCurrency: nullStr(row.OriginalCurrency),
		ExchangeRate:     trimRate(nullStr(row.ExchangeRate)),

		ReviewVersion: row.ReviewVersion,
		ReviewedBy:    row.ReviewedBy.Int64,
		ReviewedAt:    nullTime(row.ReviewedAt),
		ReviewReason:  nullStr(row.ReviewReason),
	}
	if row.SourceID.Valid {
		e.SourceID = &row.SourceID.Int64
	}
	if row.OriginalAmount.Valid {
		original := parseFloat(row.OriginalAmount.String)
		e.OriginalAmount = &original
	}
	if row.CategoryID.Valid {
		e.CategoryID = &row.CategoryID.Int64
	}
	return e
}

func categoryFromRow(id, ownerID, businessID int64, name string, color sql.NullString, createdAt sql.NullTime) domain.ExpenseCategory {
	return domain.ExpenseCategory{
		ID:         id,
		OwnerID:    ownerID,
		BusinessID: businessID,
		Name:       name,
		Color:      nullStr(color),
		CreatedAt:  nullTime(createdAt),
	}
}

// ---------------------------------------------------------------------------
// Conversion helpers
// ---------------------------------------------------------------------------

func nullableString(s string) sql.NullString {
	return sql.NullString{String: s, Valid: s != ""}
}

func nullableInt64Ptr(p *int64) sql.NullInt64 {
	if p == nil || *p == 0 {
		return sql.NullInt64{}
	}
	return sql.NullInt64{Int64: *p, Valid: true}
}

func nullStr(s sql.NullString) string {
	if s.Valid {
		return s.String
	}
	return ""
}

func nullTime(t sql.NullTime) time.Time {
	if t.Valid {
		return t.Time
	}
	return time.Time{}
}

// fmtAmount writes an amount with its currency's decimals, and never fewer
// than two, so saving an expense in dinars keeps its fils.
func fmtAmount(f float64, code string) string {
	decimals := 2
	if known, ok := currency.Lookup(code); ok && known.MinorUnits > decimals {
		decimals = known.MinorUnits
	}
	return strconv.FormatFloat(f, 'f', decimals, 64)
}

// trimRate drops the column's trailing zeros: "89500.0000000000" is "89500".
func trimRate(value string) string {
	if !strings.Contains(value, ".") {
		return value
	}
	return strings.TrimSuffix(strings.TrimRight(value, "0"), ".")
}

func nullBool(b sql.NullBool) bool {
	return b.Valid && b.Bool
}

func parseFloatNull(s sql.NullString) float64 {
	if !s.Valid {
		return 0
	}
	return parseFloat(s.String)
}

func nullEnumStr[T ~string](value T, valid bool, fallback string) string {
	if valid {
		return string(value)
	}
	return fallback
}

func parseFloat(s string) float64 {
	if s == "" {
		return 0
	}
	v, err := strconv.ParseFloat(s, 64)
	if err != nil {
		logger.Global().Warn("failed to parse expense decimal from database",
			logger.String("value", s), logger.Error(err))
		return 0
	}
	return v
}

// Ensure these are used.
var _ = fmt.Sprintf
