package cashmovements

import (
	"context"
	"database/sql"
	"fmt"
	"net/http"

	poscontract "github.com/voxire/onion/internal/contracts/pos"
	moduleinfra "github.com/voxire/onion/internal/modules/pos/cashmovements/internal/infrastructure"

	"github.com/voxire/onion/internal/modules/pos/cashmovements/internal/api"
	"github.com/voxire/onion/internal/modules/pos/cashmovements/internal/application"
	"github.com/voxire/onion/internal/platform/currency"
	"github.com/voxire/onion/internal/platform/poshistory"
	"github.com/voxire/onion/internal/platform/posoperator"
	poscashv1 "github.com/voxire/voxie/gen/go/pos/cash/v1"
)

type Module struct {
	service      *application.Service
	gate         *posoperator.Gate
	receiptLinks api.ReceiptLinks
	history      poshistory.Recorder
}

// NewModule takes Organization's currency quotes: the currencies a business
// accepts, their decimals and rates, and the rate gap threshold. Every entry
// records its rate and base amount from them.
func NewModule(ctx context.Context, db *sql.DB, quotes currency.QuoteReader) *Module {
	return &Module{service: application.NewService(ctx, moduleinfra.NewRepository(db), quotes)}
}

func (m *Module) RegisterAPI(mux *http.ServeMux) {
	if err := poscashv1.RegisterCashServiceServer(
		&api.CashAPI{Service: m.service, Gate: m.gate, ReceiptLinks: m.receiptLinks, History: m.history},
		poscashv1.WithMux(mux),
	); err != nil {
		panic(fmt.Errorf("register POS cash service: %w", err))
	}
}

func (m *Module) GetAnonymousRoutes() []string {
	return []string{}
}

// WithFinancePosting makes the Register entries of a business post to the
// Finance journal while enabled reports true for it, on the day the entry was
// made in the business's reporting time zone. A failed lookup refuses the
// entry, so the till retries it.
func (m *Module) WithFinancePosting(
	enabled func(ctx context.Context, businessID int64) (bool, error),
	timezone func(ctx context.Context, businessID int64) (string, error),
) *Module {
	m.service.SetFinancePosting(application.FinancePosting{Enabled: enabled, Timezone: timezone})
	return m
}

// SetRegisterExpenses connects expenses paid at the till to Finance, which
// turns each into a Finance expense. Without it every expense is refused.
func (m *Module) SetRegisterExpenses(expenses poscontract.RegisterExpenses) {
	m.service.SetRegisterExpenses(expenses)
}

// ReviewedEntry reads the Register entry behind a till expense for Finance, and
// reports whether the business has it.
func (m *Module) ReviewedEntry(ctx context.Context, businessID, entryID int64) (poscontract.ReviewedRegisterEntry, bool, error) {
	return m.service.ReviewedEntry(ctx, businessID, entryID)
}

// ApplyExpenseReview takes a manager's review of a till expense: a line in the
// POS History, once per version, then the entry itself.
func (m *Module) ApplyExpenseReview(ctx context.Context, businessID int64, review poscontract.RegisterExpenseReview) error {
	return api.ApplyExpenseReview(ctx, m.service, m.history, businessID, review)
}

// WithOperator lets a Register entry name the PIN employee: the gate checks
// the token verify-pin issued, that employee's permissions and their POS
// roster row.
func (m *Module) WithOperator(gate *posoperator.Gate) *Module {
	m.gate = gate
	return m
}

// WithReceiptLinks lets a Register entry carry a receipt photo: links checks
// each one is a CDN upload of the same business. Without it every photo is
// refused.
func (m *Module) WithReceiptLinks(links api.ReceiptLinks) *Module {
	m.receiptLinks = links
	return m
}

// WithHistory records every Register write in the POS History. Without it
// every Register write is refused.
func (m *Module) WithHistory(history poshistory.Recorder) *Module {
	m.history = history
	return m
}

// WithCustomers lets the Register take money from a customer: exists checks
// the customer belongs to the business, and every hook acts on each entry once
// it is recorded. Without exists every customer entry is refused.
func (m *Module) WithCustomers(exists func(ctx context.Context, businessID, customerID int64) (bool, error), hooks ...poscontract.RegisterEntryHook) *Module {
	m.service.SetCustomerExistsReader(exists)
	m.service.AddEntryHooks(hooks...)
	return m
}
