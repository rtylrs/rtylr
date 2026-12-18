package expenses

import (
	"context"
	"database/sql"
	"fmt"
	"net/http"

	poscontract "github.com/voxire/onion/internal/contracts/pos"
	moduleinfra "github.com/voxire/onion/internal/modules/finance/expenses/internal/infrastructure"

	"github.com/voxire/onion/internal/modules/finance/expenses/internal/api"
	"github.com/voxire/onion/internal/modules/finance/expenses/internal/application"
	"github.com/voxire/onion/internal/platform/currency"
	"github.com/voxire/onion/internal/platform/eventbus"
	"github.com/voxire/onion/internal/platform/posoperator"
	serverHttp "github.com/voxire/onion/internal/platform/server/http"
	financeexpensesv1 "github.com/voxire/voxie/gen/go/finance/expenses/v1"
	posexpensecategoryv1 "github.com/voxire/voxie/gen/go/pos/expense_category/v1"
)

type Module struct {
	service   *application.Service
	gate      *posoperator.Gate
	fileLinks api.FileLinks
}

func NewModule(ctx context.Context, db *sql.DB) *Module {
	return &Module{service: application.NewService(ctx, moduleinfra.NewRepository(db))}
}

func (m *Module) RegisterAPI(mux *http.ServeMux) {
	expensesAPI := api.NewExpensesAPI(m.service)
	expensesAPI.FileLinks = m.fileLinks
	if err := financeexpensesv1.RegisterExpensesServiceServer(
		expensesAPI,
		financeexpensesv1.WithMux(mux),
		// The default writer drops an error's code, which the Portal needs to
		// translate a refused review.
		financeexpensesv1.WithErrorWriter(func(w http.ResponseWriter, r *http.Request, e *financeexpensesv1.ServerError) {
			status, _, message, _, violations, cause := e.Parts()
			serverHttp.WriteContractError(w, r, status, message, violations, cause)
		}),
	); err != nil {
		panic(fmt.Errorf("register finance expenses service: %w", err))
	}
	if err := posexpensecategoryv1.RegisterExpenseCategoryServiceServer(
		&api.POSExpenseCategoryAPI{Service: m.service, Gate: m.gate},
		posexpensecategoryv1.WithMux(mux),
	); err != nil {
		panic(fmt.Errorf("register POS expense category service: %w", err))
	}
}

// WithRegisterGate lets the POS Register read expense categories under Use
// the Register, checked against the PIN employee when the till sends their
// token.
func (m *Module) WithRegisterGate(gate *posoperator.Gate) *Module {
	m.gate = gate
	return m
}

func (m *Module) WithFileLinks(links api.FileLinks) *Module {
	m.fileLinks = links
	return m
}

// ExpenseCategoryExists reports whether the category is the business's, for
// the POS Register to check before it records an expense under it.
func (m *Module) ExpenseCategoryExists(ctx context.Context, businessID, categoryID int64) (bool, error) {
	return m.service.ExpenseCategoryExists(ctx, businessID, categoryID)
}

// RecordRegisterExpense turns an expense paid at the till into a Finance
// expense, once per Register entry.
func (m *Module) RecordRegisterExpense(ctx context.Context, businessID, entryID int64, entry poscontract.RecordedRegisterEntry) error {
	return m.service.RecordRegisterExpense(ctx, businessID, entryID, entry)
}

// SetRegisterReviews lets a manager review an expense paid at the till. entries
// is the POS side, which follows each review; quotes gives the business's own
// currency and values what was paid; names shows who did what.
func (m *Module) SetRegisterReviews(entries poscontract.RegisterExpenseReviews, quotes currency.QuoteReader, names application.UserNameReader) {
	m.service.SetRegisterReviews(application.RegisterReviews{Entries: entries, Quotes: quotes, Names: names})
}

// DispatchEvent creates the Finance expense of a Register entry from its fact,
// when the till could not when the entry was recorded, and takes a manager's
// review of one to its entry, when Finance could not right after it.
func (m *Module) DispatchEvent(ctx context.Context, event eventbus.Event) error {
	switch event.Type {
	case poscontract.RegisterEntryRecordedType:
		return m.recordFromFact(ctx, event)
	case poscontract.RegisterExpenseReviewedType:
		return m.service.DeliverReviews(ctx, event.BusinessID, event.SubjectID)
	default:
		return nil
	}
}

func (m *Module) recordFromFact(ctx context.Context, event eventbus.Event) error {
	var entry poscontract.RecordedRegisterEntry
	if err := eventbus.DecodePayload(event.Payload, &entry); err != nil {
		return fmt.Errorf("register entry fact %d: %w", event.ID, err)
	}
	if entry.Type != poscontract.RegisterEntryExpense {
		return nil
	}
	return m.service.RecordRegisterExpense(ctx, event.BusinessID, event.SubjectID, entry)
}

func (m *Module) GetAnonymousRoutes() []string {
	return []string{}
}
