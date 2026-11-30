package crmsales

import (
	"context"
	"database/sql"
	"encoding/json"
	"fmt"
	"net/http"
	"strings"
	"time"

	crmcontract "github.com/voxire/onion/internal/contracts/crm"
	"github.com/voxire/onion/internal/modules/crm/crm_sales/internal/api"
	"github.com/voxire/onion/internal/modules/crm/crm_sales/internal/application"
	"github.com/voxire/onion/internal/modules/crm/crm_sales/internal/domain"
	moduleinfra "github.com/voxire/onion/internal/modules/crm/crm_sales/internal/infrastructure"
	"github.com/voxire/onion/internal/platform/eventbus"
	crmsalesv1 "github.com/voxire/voxie/gen/go/crm/sales/v1"
)

// Module is CRM sales: leads, deals in pipelines, activities, tasks, lead
// imports and contracts. docs/crm-model.md describes the flow.
type Module struct {
	service    *application.Service
	repository *moduleinfra.Repository
}

func NewModule(ctx context.Context, db *sql.DB) *Module {
	repository := moduleinfra.NewRepository(db)
	return &Module{
		service:    application.NewService(ctx, repository),
		repository: repository,
	}
}

// DispatchEvent records the customer a converted lead's person became. Links
// for pre-redesign lead contacts still in flight are ignored: nothing reads
// those contacts any more.
func (m *Module) DispatchEvent(ctx context.Context, event eventbus.Event) error {
	if event.Type != crmcontract.CustomerLinkedType {
		return nil
	}
	payload, err := eventbus.PayloadJSON(event.Payload)
	if err != nil {
		return fmt.Errorf("encode crm customer link event: %w", err)
	}
	var linked crmcontract.CustomerLinked
	if err := json.Unmarshal(payload, &linked); err != nil {
		return fmt.Errorf("decode crm customer link event: %w", err)
	}
	if linked.SourceType != moduleinfra.LeadSubjectType {
		return nil
	}
	if event.BusinessID <= 0 || linked.SourceID <= 0 || linked.CustomerID <= 0 {
		return fmt.Errorf("crm customer link event requires positive business, source, and customer ids")
	}
	return m.service.LinkLeadCustomer(ctx, event.BusinessID, linked.SourceID, linked.CustomerID)
}

// RegisterAPI mounts the generated crm.sales.v1 services on the shared oneKit
// mux.
func (m *Module) RegisterAPI(mux *http.ServeMux) {
	salesAPI := api.New(m.service)
	registrations := []struct {
		name     string
		register func() error
	}{
		{"lead", func() error { return crmsalesv1.RegisterLeadServiceServer(mux, salesAPI) }},
		{"activity", func() error { return crmsalesv1.RegisterActivityServiceServer(mux, salesAPI) }},
		{"deal", func() error { return crmsalesv1.RegisterDealServiceServer(mux, salesAPI) }},
		{"lead import", func() error { return crmsalesv1.RegisterLeadImportServiceServer(mux, salesAPI) }},
		{"contract", func() error { return crmsalesv1.RegisterContractServiceServer(mux, salesAPI) }},
	}
	for _, registration := range registrations {
		if err := registration.register(); err != nil {
			panic(fmt.Errorf("register crm sales %s service: %w", registration.name, err))
		}
	}
}

func (m *Module) WithMembershipReader(reader func(context.Context, int64, int64) (bool, error)) *Module {
	m.repository.WithMembershipReader(reader)
	return m
}

// Rep is a teammate work can be assigned to.
type Rep struct {
	ID   int64
	Name string
}

// WithRepReader supplies the business's assignable teammates (owner and
// active members) for the rep pickers.
// SalesNotice is one thing to tell people about a lead or a deal.
type SalesNotice = domain.SalesNotice

// SalesNotifier delivers sales notices; an adapter over notifications.
type SalesNotifier = domain.SalesNotifier

// What a sales notice is about, and what happened.
const (
	NoticeLead         = domain.NoticeLead
	NoticeDeal         = domain.NoticeDeal
	NoticeAssigned     = domain.NoticeAssigned
	NoticeStageChanged = domain.NoticeStageChanged
	NoticeImported     = domain.NoticeImported
	NoticeCaptured     = domain.NoticeCaptured
)

// WithNotifier lets assignments and deal moves reach the people they concern.
func (m *Module) WithNotifier(notifier SalesNotifier) *Module {
	m.service.SetNotifier(notifier)
	return m
}

func (m *Module) WithRepReader(reader func(context.Context, int64) ([]Rep, error)) *Module {
	m.repository.WithRepReader(func(ctx context.Context, businessID int64) ([]domain.Rep, error) {
		reps, err := reader(ctx, businessID)
		if err != nil {
			return nil, err
		}
		result := make([]domain.Rep, 0, len(reps))
		for _, rep := range reps {
			result = append(result, domain.Rep(rep))
		}
		return result, nil
	})
	return m
}

// OpenDealPipeline reports how many deals are open and their first-year
// value in minor units, for the Insights business overview.
func (m *Module) OpenDealPipeline(ctx context.Context, businessID int64) (int64, int64, error) {
	deals, value, err := m.repository.OpenDealPipeline(ctx, businessID)
	return deals, int64(value), err
}

// WonDealsBetween reports how many deals were won with closed_at in
// [from, to] and their first-year value in minor units.
func (m *Module) WonDealsBetween(ctx context.Context, businessID int64, from, to time.Time) (int64, int64, error) {
	deals, value, err := m.repository.WonDealsBetween(ctx, businessID, from, to)
	return deals, int64(value), err
}

// RecurringRevenue reports the signed recurring contracts active at now and
// their MRR in minor units, at now and as of monthStart.
func (m *Module) RecurringRevenue(ctx context.Context, businessID int64, monthStart, now time.Time) (contracts, mrr, mrrAtMonthStart int64, err error) {
	contracts, current, atMonthStart, err := m.repository.RecurringRevenue(ctx, businessID, monthStart, now)
	return contracts, int64(current), int64(atMonthStart), err
}

// ExternalLead is a product sign-up captured into a workspace's CRM leads.
type ExternalLead struct {
	FirstName   string
	LastName    string
	Email       string
	Phone       string
	CompanyName string
	Website     string
	Source      string
	Notes       string
}

// CaptureLeadIfNew inserts a CRM lead for businessID unless a lead with the
// same source and email (or company name when email is absent) already exists,
// and asks the people who hand out leads to take or assign it.
func (m *Module) CaptureLeadIfNew(ctx context.Context, businessID, actorID int64, in ExternalLead) (bool, error) {
	email := strings.ToLower(strings.TrimSpace(in.Email))
	company := strings.TrimSpace(in.CompanyName)
	source := strings.TrimSpace(in.Source)
	search := email
	if search == "" {
		search = company
	}
	if search != "" {
		now := time.Now().UTC()
		existing, err := m.service.ListLeads(ctx, businessID, domain.LeadFilter{
			Sources: []string{source},
			Search:  search,
			Limit:   20,
		}, domain.CallerDay{Date: now, StartUTC: now})
		if err != nil {
			return false, err
		}
		for _, item := range existing.Leads {
			if email != "" && strings.EqualFold(item.Email, email) {
				return false, nil
			}
			if email == "" && company != "" && strings.EqualFold(item.CompanyName, company) {
				return false, nil
			}
		}
	}
	lead, err := m.service.CreateLead(ctx, businessID, actorID, domain.LeadInput{
		FirstName:   in.FirstName,
		LastName:    in.LastName,
		Email:       email,
		Phone:       in.Phone,
		CompanyName: company,
		Website:     in.Website,
		Source:      source,
		Notes:       in.Notes,
	})
	if err != nil {
		return false, err
	}
	m.service.AnnounceCapturedLead(ctx, businessID, lead)
	return true, nil
}
