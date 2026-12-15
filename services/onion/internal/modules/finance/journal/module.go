package journal

import (
	"context"
	"database/sql"
	"fmt"
	"net/http"

	poscontract "github.com/voxire/onion/internal/contracts/pos"
	"github.com/voxire/onion/internal/modules/finance/journal/internal/api"
	"github.com/voxire/onion/internal/modules/finance/journal/internal/application"
	"github.com/voxire/onion/internal/modules/finance/journal/internal/domain"
	moduleinfra "github.com/voxire/onion/internal/modules/finance/journal/internal/infrastructure"
	"github.com/voxire/onion/internal/platform/eventbus"
	"github.com/voxire/onion/internal/platform/financeaccounts"
	"github.com/voxire/onion/internal/platform/financejournal"
	financejournalv1 "github.com/voxire/voxie/gen/go/finance/journal/v1"
)

type Module struct {
	service *application.Service
}

func (m *Module) SetPayrollAccountProvider(provider financeaccounts.PayrollAccountProvider) {
	m.service.SetPayrollAccountProvider(provider)
}

// SetLedgerAccountProvider supplies the accounts operational postings use.
func (m *Module) SetLedgerAccountProvider(provider financeaccounts.LedgerAccountProvider) {
	m.service.SetLedgerAccountProvider(provider)
}

// SetRegisterAccountProvider supplies the drawer, safe and clearing accounts
// Register entries post to.
func (m *Module) SetRegisterAccountProvider(provider financeaccounts.RegisterAccountProvider) {
	m.service.SetRegisterAccountProvider(provider)
}

// DispatchEvent posts a POS Register entry to the journal. The POS publishes
// the fact with the entry, so every entry recorded while the business posts
// Register entries reaches the journal once, however late it is delivered.
func (m *Module) DispatchEvent(ctx context.Context, event eventbus.Event) error {
	if event.Type != poscontract.RegisterEntryRecordedType {
		return nil
	}
	if event.SubjectType != poscontract.RegisterEntrySubjectType || event.BusinessID <= 0 || event.SubjectID <= 0 {
		return fmt.Errorf("register entry fact %d has an unexpected subject %q %d", event.ID, event.SubjectType, event.SubjectID)
	}
	var entry poscontract.RecordedRegisterEntry
	if err := eventbus.DecodePayload(event.Payload, &entry); err != nil {
		return fmt.Errorf("decode register entry fact %d: %w", event.ID, err)
	}
	return m.service.PostRegisterEntry(ctx, domain.RegisterPosting{
		EntryID:      event.SubjectID,
		BusinessID:   event.BusinessID,
		LocationID:   entry.LocationID,
		LocationName: entry.LocationName,
		Type:         entry.Type,
		From:         entry.From,
		To:           entry.To,
		Amount:       entry.Amount,
		Currency:     entry.Currency,
		OccurredOn:   entry.OccurredOn,
		Description:  entry.Description,
	})
}

// LedgerSyncer lets other modules post outstanding expenses and payments
// before reading the ledger.
func (m *Module) LedgerSyncer() financejournal.LedgerSyncer {
	return m.service
}

func NewModule(ctx context.Context, db *sql.DB) *Module {
	return &Module{service: application.NewService(ctx, moduleinfra.NewRepository(db))}
}

// PayrollPoster adapts the central journal service to the payroll module's
// finance boundary. Keeping the adapter here ensures payroll cannot bypass
// journal validation, posting, or idempotency rules.
func (m *Module) PayrollPoster() financejournal.PayrollJournalPoster {
	return payrollPoster{service: m.service}
}

type payrollPoster struct {
	service *application.Service
}

func (p payrollPoster) PostPayrollJournal(ctx context.Context, entry financejournal.PayrollJournalEntry) error {
	return p.service.PostPayrollJournal(ctx, entry)
}

func (m *Module) RegisterAPI(mux *http.ServeMux) {
	if err := financejournalv1.RegisterJournalServiceServer(
		api.NewJournalAPI(m.service),
		financejournalv1.WithMux(mux),
	); err != nil {
		panic(fmt.Errorf("register finance journal service: %w", err))
	}
}

func (m *Module) GetAnonymousRoutes() []string {
	return []string{}
}
