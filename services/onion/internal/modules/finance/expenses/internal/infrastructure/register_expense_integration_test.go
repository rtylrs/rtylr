package infrastructure_test

import (
	"context"
	"database/sql"
	"errors"
	"fmt"
	"os"
	"path/filepath"
	"strings"
	"testing"
	"time"

	"github.com/voxire/onion/internal/modules/finance/expenses/internal/domain"
	"github.com/voxire/onion/internal/modules/finance/expenses/internal/infrastructure"
	"github.com/voxire/onion/internal/testutil"
)

func registerExpense(business, entry int64) domain.RegisterExpense {
	return domain.RegisterExpense{
		BusinessID: business, EntryID: entry, Amount: "20.000", Currency: "EUR", Description: "Ice", Status: "pending",
		OriginalAmount: "20.000", OriginalCurrency: "EUR", ExpenseDate: time.Date(2026, 12, 15, 0, 0, 0, 0, time.UTC),
	}
}

// Two businesses can have the same entry id; each keeps its own expense, its
// own photo, and neither can be deleted from Finance.
func TestRegisterExpenseIsOnePerBusinessAndEntry(t *testing.T) {
	db := testutil.OpenDB(t)
	ctx := context.Background()
	repo := infrastructure.NewRepository(db)
	a := int64(993_000_000) + time.Now().UnixNano()%1_000_000*2
	b := a + 1
	t.Cleanup(func() { _, _ = db.Exec(`DELETE FROM finance_expenses WHERE business_id IN (?, ?)`, a, b) })

	for _, business := range []int64{a, b} {
		if err := repo.CreateRegisterExpense(ctx, registerExpense(business, 41)); err != nil {
			t.Fatal(err)
		}
	}
	if err := repo.CreateRegisterExpense(ctx, registerExpense(a, 41)); !errors.Is(err, domain.ErrSourceExists) {
		t.Fatalf("second expense of one entry: %v, want ErrSourceExists", err)
	}
	for _, link := range []string{"https://cdn.example.test/1.jpg", "https://cdn.example.test/2.jpg"} {
		if err := repo.FillRegisterExpenseReceipt(ctx, a, 41, link); err != nil {
			t.Fatal(err)
		}
	}
	mine, theirs := only(t, repo, a), only(t, repo, b)
	if mine.ReceiptURL != "https://cdn.example.test/1.jpg" || theirs.ReceiptURL != "" {
		t.Fatalf("photos %q and %q, want the first on the first business only", mine.ReceiptURL, theirs.ReceiptURL)
	}
	if mine.SourceType != domain.SourceRegisterEntry || mine.SourceID == nil || *mine.SourceID != 41 || mine.ReviewStatus != domain.ReviewPending ||
		mine.OriginalAmount == nil || *mine.OriginalAmount != 20 || mine.OriginalCurrency != "EUR" {
		t.Fatalf("expense %+v", mine)
	}
	if err := repo.Delete(ctx, a, mine.ID); !errors.Is(err, domain.ErrRegisterExpenseKept) {
		t.Fatalf("delete: %v, want ErrRegisterExpenseKept", err)
	}
}

// The general edit would leave the Register entry behind, so the repository
// itself refuses it for an expense from the till.
func TestARegisterExpenseIsNotEditedAsOneEnteredInFinance(t *testing.T) {
	db := testutil.OpenDB(t)
	ctx := context.Background()
	repo := infrastructure.NewRepository(db)
	business := int64(995_000_000) + time.Now().UnixNano()%1_000_000
	t.Cleanup(func() { _, _ = db.Exec(`DELETE FROM finance_expenses WHERE business_id = ?`, business) })
	if err := repo.CreateRegisterExpense(ctx, registerExpense(business, 5)); err != nil {
		t.Fatal(err)
	}
	before := only(t, repo, business)
	if err := repo.Update(ctx, domain.ExpenseUpdateInput{
		ID: before.ID, BusinessID: business, Amount: 6.735, Currency: "KWD", Description: "Ice", PaymentMethod: "cash", ExpenseDate: before.ExpenseDate,
	}); !errors.Is(err, domain.ErrRegisterExpenseNeedsReview) {
		t.Fatalf("edit: %v, want ErrRegisterExpenseNeedsReview", err)
	}
	if after := only(t, repo, business); after.Amount != before.Amount || after.Currency != before.Currency {
		t.Fatalf("expense %+v", after)
	}
}

func only(t *testing.T, repo *infrastructure.Repository, business int64) domain.Expense {
	t.Helper()
	list, err := repo.List(context.Background(), business)
	if err != nil || len(list) != 1 {
		t.Fatalf("expenses of %d = %v, %v; want one", business, list, err)
	}
	return list[0]
}

// migration splits a migration file into its statements.
func migration(t *testing.T, name string) []string {
	t.Helper()
	raw, err := os.ReadFile(filepath.Join("..", "..", "sql", name))
	if err != nil {
		t.Fatal(err)
	}
	var lines, statements []string
	for _, line := range strings.Split(string(raw), "\n") {
		if !strings.HasPrefix(strings.TrimSpace(line), "--") {
			lines = append(lines, line)
		}
	}
	for _, stmt := range strings.Split(strings.Join(lines, "\n"), ";") {
		if strings.TrimSpace(stmt) != "" {
			statements = append(statements, stmt)
		}
	}
	return statements
}

// The migrations run on the table as production has had it and leave what is
// there as it was. Running them again changes nothing.
func TestRegisterExpensesMigrationKeepsExistingExpenses(t *testing.T) {
	db := testutil.OpenDB(t)
	conn, err := db.Conn(context.Background())
	if err != nil {
		t.Fatal(err)
	}
	defer func() { _ = conn.Close() }()
	ctx := context.Background()
	table := fmt.Sprintf("zz_fex_%d", time.Now().UnixNano())
	exec := func(stmt string) {
		t.Helper()
		if _, err := conn.ExecContext(ctx, stmt); err != nil {
			t.Fatalf("%s: %v", stmt, err)
		}
	}
	exec("CREATE TABLE " + table + ` (id bigint NOT NULL AUTO_INCREMENT PRIMARY KEY, business_id bigint NOT NULL, amount decimal(10,2) NOT NULL,
		expense_date date NOT NULL, tax_amount decimal(10,2) DEFAULT '0.00', status varchar(50) DEFAULT 'pending')`)
	t.Cleanup(func() { _, _ = db.Exec("DROP TABLE IF EXISTS " + table) })
	exec("INSERT INTO " + table + " (business_id, amount, expense_date, tax_amount, status) VALUES (1, 12.50, '2026-12-01', 1.25, 'approved'), (1, 99999999.99, '2026-12-01', 0, 'pending')")

	for range 2 {
		for _, stmt := range append(migration(t, "migration_20261215_register_expenses.sql"), migration(t, "migration_20261217_register_expense_review.sql")...) {
			exec(strings.ReplaceAll(stmt, "finance_expenses", table))
		}
	}
	var got sql.NullString
	if err := conn.QueryRowContext(ctx, "SELECT GROUP_CONCAT(CONCAT_WS('|', amount, tax_amount, status, review_status, COALESCE(source_type, 'none'), review_version, COALESCE(reviewed_by, 'none'), COALESCE(reviewed_at, 'none'), COALESCE(review_reason, 'none')) ORDER BY id SEPARATOR ' ') FROM "+table).Scan(&got); err != nil {
		t.Fatal(err)
	}
	if want := "12.500|1.250|approved|none|none|0|none|none|none 99999999.990|0.000|pending|none|none|0|none|none|none"; got.String != want {
		t.Fatalf("after the migration\n got %s\nwant %s", got.String, want)
	}
	exec("INSERT INTO " + table + " (business_id, amount, expense_date) VALUES (1, 8950000000.125, '2026-12-01')")
}
