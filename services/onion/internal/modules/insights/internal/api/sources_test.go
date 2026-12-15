package api

import (
	"context"
	"database/sql"
	"time"

	crmsales "github.com/voxire/onion/internal/modules/crm/crm_sales"
	"github.com/voxire/onion/internal/modules/crm/customers"
	"github.com/voxire/onion/internal/modules/erp/inventory"
	"github.com/voxire/onion/internal/modules/erp/products"
	"github.com/voxire/onion/internal/modules/erp/suppliers"
	financereports "github.com/voxire/onion/internal/modules/finance/finance_reports"
	flowinsights "github.com/voxire/onion/internal/modules/flow/insights"
	"github.com/voxire/onion/internal/modules/hr/hr_reports"
	"github.com/voxire/onion/internal/modules/insights/internal/application"
	"github.com/voxire/onion/internal/modules/insights/internal/domain"
	"github.com/voxire/onion/internal/modules/insights/internal/infrastructure"
	"github.com/voxire/onion/internal/modules/organization/business"
	"github.com/voxire/onion/internal/modules/organization/scopes"
	"github.com/voxire/onion/internal/modules/pos/cashmovements"
	poslocations "github.com/voxire/onion/internal/modules/pos/locations"
	posorders "github.com/voxire/onion/internal/modules/pos/orders"
	possessions "github.com/voxire/onion/internal/modules/pos/sessions"
)

// testRepository wires the real owning modules, so these tests cover the
// owners' reads as well as how Insights combines them.
func testRepository(db *sql.DB) *infrastructure.Repository {
	ctx := context.Background()
	financeReports := financereports.NewModule(ctx, db)
	return infrastructure.NewRepository(db, infrastructure.Sources{
		Finance:           financeReports,
		HR:                hr_reports.NewModule(ctx, db),
		ERP:               products.NewModule(ctx, db),
		POS:               posorders.NewModule(ctx, db),
		CRM:               customers.NewModule(ctx, db),
		RegisterCash:      cashmovements.NewInsightsReader(db),
		RegisterSessions:  possessions.NewInsightsReader(db),
		RegisterLocations: poslocations.NewModule(ctx, db),
		RegisterWasteERP:  inventory.NewInsightsWasteReader(db),
		RegisterWastePOS:  poslocations.NewInsightsWasteReader(db),
		Suppliers:         suppliers.NewInsightsReader(db),
		ExpenseCategories: financeReports,
		Business:          business.NewModule(ctx, db),
		Users:             testBusinessUserNames{reader: scopes.NewReader(db)},
	})
}

// testDashboardReaders wires the real owners of the dashboard's headline
// figures.
func testDashboardReaders(db *sql.DB) application.DashboardReaders {
	ctx := context.Background()
	return application.DashboardReaders{
		Finance:  financereports.NewModule(ctx, db),
		POS:      posorders.NewModule(ctx, db),
		CRM:      customers.NewModule(ctx, db),
		CRMSales: crmsales.NewModule(ctx, db),
		Flow:     flowHours{flowinsights.NewModule(ctx, db)},
		// The project dashboard reads the same owners.
		FlowProjects:    flowHours{flowinsights.NewModule(ctx, db)},
		FinanceProjects: financereports.NewModule(ctx, db),
	}
}

// flowHours stands in for insights/adapters, which this package cannot import
// without a cycle.
type flowHours struct{ module *flowinsights.Module }

func (f flowHours) FlowLoggedTime(ctx context.Context, businessID int64, from, to time.Time) (domain.FlowLoggedTime, error) {
	result, err := f.module.FlowLoggedTime(ctx, businessID, from, to)
	if err != nil {
		return domain.FlowLoggedTime{}, err
	}
	projects := make([]domain.FlowProjectTime, 0, len(result.Projects))
	for _, p := range result.Projects {
		projects = append(projects, domain.FlowProjectTime{ProjectID: p.ProjectID, Name: p.Name, Visibility: p.Visibility, Status: p.Status, Minutes: p.Minutes})
	}
	return domain.FlowLoggedTime{TotalMinutes: result.TotalMinutes, Projects: projects}, nil
}

func (f flowHours) FlowDashboardProjects(ctx context.Context, businessID, userID int64) ([]domain.DashboardProject, error) {
	result, err := f.module.FlowDashboardProjects(ctx, businessID, userID)
	if err != nil {
		return nil, err
	}
	projects := make([]domain.DashboardProject, 0, len(result))
	for _, p := range result {
		projects = append(projects, domain.DashboardProject(p))
	}
	return projects, nil
}

func (f flowHours) FlowDashboardProject(ctx context.Context, businessID, userID, projectID int64) (domain.DashboardProject, bool, error) {
	p, found, err := f.module.FlowDashboardProject(ctx, businessID, userID, projectID)
	return domain.DashboardProject(p), found, err
}

func (f flowHours) FlowProjectProgress(ctx context.Context, businessID, projectID int64) (domain.FlowProjectProgress, error) {
	result, err := f.module.FlowProjectProgress(ctx, businessID, projectID)
	if err != nil {
		return domain.FlowProjectProgress{}, err
	}
	overdue := make([]domain.ProjectOverdueTask, 0, len(result.Overdue))
	for _, task := range result.Overdue {
		overdue = append(overdue, domain.ProjectOverdueTask(task))
	}
	return domain.FlowProjectProgress{TotalTasks: result.TotalTasks, CompletedTasks: result.CompletedTasks, OverdueTasks: result.OverdueTasks, Overdue: overdue}, nil
}

func (f flowHours) FlowProjectTime(ctx context.Context, businessID, projectID int64, thisFrom, thisTo, priorFrom, priorTo time.Time) (domain.FlowProjectTimeTotals, error) {
	result, err := f.module.FlowProjectTime(ctx, businessID, projectID, thisFrom, thisTo, priorFrom, priorTo)
	return domain.FlowProjectTimeTotals(result), err
}

type testBusinessUserNames struct{ reader *scopes.Reader }

func (u testBusinessUserNames) InsightsBusinessUserNames(ctx context.Context, businessID int64, userIDs []int64) (map[int64]string, error) {
	users, err := u.reader.BusinessUsers(ctx, businessID, userIDs)
	if err != nil {
		return nil, err
	}
	out := make(map[int64]string, len(users))
	for _, user := range users {
		if user.Name != "" {
			out[user.ID] = user.Name
		} else if user.Email != "" {
			out[user.ID] = user.Email
		}
	}
	return out, nil
}
