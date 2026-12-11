package infrastructure_test

import (
	"context"
	"fmt"
	"testing"
	"time"

	"github.com/voxire/onion/internal/modules/crm/crm_sales/internal/application"
	"github.com/voxire/onion/internal/modules/crm/crm_sales/internal/domain"
)

// Fixture members of the business besides the owner, who acts in these tests.
const (
	repA = int64(1002)
	repB = int64(1003)
)

type resolution struct {
	subject string
	id      int64
	userID  int64
}

type salesInbox struct {
	notices  []domain.SalesNotice
	resolved []resolution
	managers []int64
}

func (b *salesInbox) Managers(context.Context, int64) ([]int64, error) {
	return b.managers, nil
}

func (b *salesInbox) Notify(_ context.Context, n domain.SalesNotice) error {
	b.notices = append(b.notices, n)
	return nil
}

func (b *salesInbox) Resolve(_ context.Context, _ int64, subject string, id, userID int64) error {
	b.resolved = append(b.resolved, resolution{subject: subject, id: id, userID: userID})
	return nil
}

func (b *salesInbox) take() []domain.SalesNotice {
	out := b.notices
	b.notices = nil
	return out
}

func (b *salesInbox) cleared(subject string, id, userID int64) bool {
	for _, r := range b.resolved {
		if r.subject == subject && r.id == id && r.userID == userID {
			return true
		}
	}
	return false
}

func newNotifyingService(t *testing.T) (*application.Service, *salesInbox) {
	t.Helper()
	svc, _ := newService(t)
	inbox := &salesInbox{}
	svc.SetNotifier(inbox)
	return svc, inbox
}

func assertAssigned(t *testing.T, got []domain.SalesNotice, subject string, id, to int64) {
	t.Helper()
	if len(got) != 1 {
		t.Fatalf("notices = %+v, want one assignment", got)
	}
	n := got[0]
	if n.Subject != subject || n.Event != domain.NoticeAssigned || n.ID != id || !n.NeedsAction ||
		len(n.Recipients) != 1 || n.Recipients[0] != to || n.ActorID != actor {
		t.Fatalf("assignment = %+v, want %s %d to %d", n, subject, id, to)
	}
}

func TestLeadAssignmentsReachTheNewOwnerAndClearForThePreviousOne(t *testing.T) {
	svc, inbox := newNotifyingService(t)
	ctx := context.Background()
	company := unique(t, "Cedar")

	lead, err := svc.CreateLead(ctx, business, actor, domain.LeadInput{CompanyName: company, AssignedTo: ptr(repA)})
	if err != nil {
		t.Fatalf("CreateLead: %v", err)
	}
	assertAssigned(t, inbox.take(), domain.NoticeLead, lead.ID, repA)

	changes := domain.LeadChanges{LeadInput: domain.LeadInput{CompanyName: company, AssignedTo: ptr(repB)}}
	if _, err := svc.UpdateLead(ctx, business, actor, lead.ID, changes); err != nil {
		t.Fatalf("UpdateLead: %v", err)
	}
	assertAssigned(t, inbox.take(), domain.NoticeLead, lead.ID, repB)
	if !inbox.cleared(domain.NoticeLead, lead.ID, repA) {
		t.Fatal("the previous owner's assignment stayed open")
	}

	// Editing anything else, or taking the lead yourself, tells nobody.
	changes.Notes = "Prefers mornings"
	if _, err := svc.UpdateLead(ctx, business, actor, lead.ID, changes); err != nil {
		t.Fatalf("UpdateLead (notes): %v", err)
	}
	changes.AssignedTo = ptr(actor)
	if _, err := svc.UpdateLead(ctx, business, actor, lead.ID, changes); err != nil {
		t.Fatalf("UpdateLead (self): %v", err)
	}
	if got := inbox.take(); len(got) != 0 {
		t.Fatalf("told %+v", got)
	}
	if !inbox.cleared(domain.NoticeLead, lead.ID, repB) {
		t.Fatal("taking the lead did not clear the last owner's assignment")
	}

	// A lead no longer being worked asks nothing more of anyone.
	changes.Status = domain.LeadDisqualified
	changes.DisqualifyReason = "No budget"
	if _, err := svc.UpdateLead(ctx, business, actor, lead.ID, changes); err != nil {
		t.Fatalf("UpdateLead (disqualify): %v", err)
	}
	if !inbox.cleared(domain.NoticeLead, lead.ID, 0) {
		t.Fatal("disqualifying the lead left its assignment open")
	}
}

func TestBulkAssignmentAnnouncesOnlyRealHandovers(t *testing.T) {
	svc, inbox := newNotifyingService(t)
	ctx := context.Background()
	mine, err := svc.CreateLead(ctx, business, actor, domain.LeadInput{CompanyName: unique(t, "Mine"), AssignedTo: ptr(repA)})
	if err != nil {
		t.Fatalf("CreateLead: %v", err)
	}
	other, err := svc.CreateLead(ctx, business, actor, domain.LeadInput{CompanyName: unique(t, "Other"), AssignedTo: ptr(repB)})
	if err != nil {
		t.Fatalf("CreateLead: %v", err)
	}
	inbox.take()

	if _, err := svc.UpdateLeads(ctx, business, actor, domain.BulkLeadUpdate{IDs: []int64{mine.ID, other.ID}, AssignTo: ptr(repA)}); err != nil {
		t.Fatalf("UpdateLeads: %v", err)
	}
	// repA already had one of them, so only the other is news.
	assertAssigned(t, inbox.take(), domain.NoticeLead, other.ID, repA)
	if !inbox.cleared(domain.NoticeLead, other.ID, repB) {
		t.Fatal("the bulk handover did not clear the previous owner's assignment")
	}

	if _, err := svc.UpdateLeads(ctx, business, actor, domain.BulkLeadUpdate{IDs: []int64{mine.ID}, Status: domain.LeadDisqualified, DisqualifyReason: "Duplicate"}); err != nil {
		t.Fatalf("UpdateLeads (disqualify): %v", err)
	}
	if !inbox.cleared(domain.NoticeLead, mine.ID, 0) {
		t.Fatal("disqualifying in bulk left the assignment open")
	}
}

func TestDealAssignmentMovesAndClosing(t *testing.T) {
	svc, inbox := newNotifyingService(t)
	ctx := context.Background()

	lead, err := svc.CreateLead(ctx, business, actor, domain.LeadInput{CompanyName: unique(t, "Bakery")})
	if err != nil {
		t.Fatalf("CreateLead: %v", err)
	}
	_, deal, err := svc.ConvertLead(ctx, business, actor, lead.ID, domain.ConvertLeadInput{
		CreateDeal: true, Deal: domain.DealInput{Title: unique(t, "Bakery deal"), AssignedTo: ptr(repA)},
	})
	if err != nil || deal == nil {
		t.Fatalf("ConvertLead: %v", err)
	}
	if !inbox.cleared(domain.NoticeLead, lead.ID, 0) {
		t.Fatal("the converted lead's assignment stayed open")
	}
	got := inbox.take()
	assertAssigned(t, got, domain.NoticeDeal, deal.ID, repA)
	if got[0].Context == "" {
		t.Fatal("the deal notice does not name its pipeline")
	}

	pipelines, err := svc.ListPipelines(ctx, business)
	if err != nil {
		t.Fatalf("ListPipelines: %v", err)
	}
	var stages []domain.Stage
	for _, p := range pipelines {
		if p.ID == deal.PipelineID {
			stages = p.Stages
		}
	}
	var next domain.Stage
	for _, stage := range stages {
		if stage.Kind == domain.StageOpen && stage.ID != deal.StageID {
			next = stage
			break
		}
	}
	if next.ID == 0 {
		t.Fatal("no other open stage in the default pipeline")
	}
	if _, err := svc.MoveDeal(ctx, business, actor, deal.ID, next.ID); err != nil {
		t.Fatalf("MoveDeal: %v", err)
	}
	moved := inbox.take()
	if len(moved) != 1 || moved[0].Event != domain.NoticeStageChanged || moved[0].Detail != next.Name ||
		moved[0].NeedsAction || moved[0].Recipients[0] != repA {
		t.Fatalf("move notice = %+v", moved)
	}

	// The owner moving their own deal tells nobody.
	if _, err := svc.MoveDeal(ctx, business, repA, deal.ID, deal.StageID); err != nil {
		t.Fatalf("MoveDeal (owner): %v", err)
	}
	if got := inbox.take(); len(got) != 0 {
		t.Fatalf("told the owner about their own move: %+v", got)
	}

	if _, _, err := svc.WinDeal(ctx, business, actor, deal.ID, domain.WinDealInput{}); err != nil {
		t.Fatalf("WinDeal: %v", err)
	}
	won := inbox.take()
	if len(won) != 1 || won[0].Event != domain.NoticeStageChanged {
		t.Fatalf("win notice = %+v", won)
	}
	if !inbox.cleared(domain.NoticeDeal, deal.ID, 0) {
		t.Fatal("a won deal's assignment stayed open")
	}
}

func TestAFinishedImportSumsUpEachRepsLeadsOnce(t *testing.T) {
	svc, inbox := newNotifyingService(t)
	ctx := context.Background()
	stamp := time.Now().UnixNano()
	batch, err := svc.StartImport(ctx, business, actor, "spring.csv", 4)
	if err != nil {
		t.Fatalf("StartImport: %v", err)
	}
	lead := func(row int, to *int64) domain.ImportRow {
		return domain.ImportRow{Row: row, Lead: domain.LeadInput{
			FirstName: fmt.Sprintf("Row %d", row), Email: fmt.Sprintf("import%d+%d@example.com", row, stamp), AssignedTo: to,
		}}
	}
	// The chunk goes to repA unless a row names someone else; one row is the
	// importer's own.
	rows := []domain.ImportRow{lead(2, nil), lead(3, nil), lead(4, ptr(repB)), lead(5, ptr(actor))}
	if _, err := svc.ImportLeadRows(ctx, business, actor, batch.ID, domain.ImportOptions{AssignedTo: ptr(repA)}, rows); err != nil {
		t.Fatalf("ImportLeadRows: %v", err)
	}
	if got := inbox.take(); len(got) != 0 {
		t.Fatalf("told before the import finished: %+v", got)
	}
	if _, err := svc.FinishImport(ctx, business, batch.ID); err != nil {
		t.Fatalf("FinishImport: %v", err)
	}
	got := map[int64]domain.SalesNotice{}
	for _, n := range inbox.take() {
		if len(n.Recipients) != 1 {
			t.Fatalf("summary for several people: %+v", n)
		}
		got[n.Recipients[0]] = n
	}
	if len(got) != 2 {
		t.Fatalf("summaries = %+v, want one for repA and one for repB", got)
	}
	for rep, count := range map[int64]string{repA: "2", repB: "1"} {
		n := got[rep]
		if n.Event != domain.NoticeImported || n.ID != batch.ID || n.Title != "spring.csv" || n.Detail != count ||
			n.ActorID != actor || n.NeedsAction {
			t.Fatalf("summary for %d = %+v, want %s leads", rep, n, count)
		}
	}
}

func TestACapturedLeadWaitsForSomeoneToTakeIt(t *testing.T) {
	svc, inbox := newNotifyingService(t)
	inbox.managers = []int64{actor, repA}
	ctx := context.Background()

	lead, err := svc.CreateLead(ctx, business, actor, domain.LeadInput{CompanyName: unique(t, "Pager venue"), Source: "rennili"})
	if err != nil {
		t.Fatalf("CreateLead: %v", err)
	}
	svc.AnnounceCapturedLead(ctx, business, lead)
	got := inbox.take()
	if len(got) != 1 {
		t.Fatalf("notices = %+v, want one call to take the lead", got)
	}
	n := got[0]
	// Nobody acted, so the owner who hands out leads hears too.
	if n.Event != domain.NoticeCaptured || n.ID != lead.ID || !n.NeedsAction || n.ActorID != 0 ||
		n.Detail != "rennili" || len(n.Recipients) != 2 {
		t.Fatalf("captured notice = %+v", n)
	}
	if inbox.cleared(domain.NoticeLead, lead.ID, 0) {
		t.Fatal("the call cleared before anyone took the lead")
	}

	// Editing it without an owner keeps the call open; giving it to repB ends it.
	changes := domain.LeadChanges{LeadInput: domain.LeadInput{CompanyName: lead.CompanyName, Source: "rennili", Notes: "Called once"}}
	if _, err := svc.UpdateLead(ctx, business, actor, lead.ID, changes); err != nil {
		t.Fatalf("UpdateLead (notes): %v", err)
	}
	if inbox.cleared(domain.NoticeLead, lead.ID, 0) {
		t.Fatal("an edit without an owner cleared the call")
	}
	changes.AssignedTo = ptr(repB)
	if _, err := svc.UpdateLead(ctx, business, actor, lead.ID, changes); err != nil {
		t.Fatalf("UpdateLead (assign): %v", err)
	}
	if !inbox.cleared(domain.NoticeLead, lead.ID, 0) {
		t.Fatal("assigning the lead left the call to take it open")
	}
	assertAssigned(t, inbox.take(), domain.NoticeLead, lead.ID, repB)

	// A lead that arrives with an owner, or with nobody to hand it out, asks
	// nobody.
	owned, err := svc.CreateLead(ctx, business, actor, domain.LeadInput{CompanyName: unique(t, "Owned"), AssignedTo: ptr(repA)})
	if err != nil {
		t.Fatalf("CreateLead (owned): %v", err)
	}
	inbox.take()
	svc.AnnounceCapturedLead(ctx, business, owned)
	inbox.managers = nil
	svc.AnnounceCapturedLead(ctx, business, lead)
	if got := inbox.take(); len(got) != 0 {
		t.Fatalf("told %+v", got)
	}
}

func TestBulkAssigningCapturedLeadsClearsTheirCalls(t *testing.T) {
	svc, inbox := newNotifyingService(t)
	inbox.managers = []int64{repA}
	ctx := context.Background()
	lead, err := svc.CreateLead(ctx, business, actor, domain.LeadInput{CompanyName: unique(t, "Bulk venue"), Source: "rennili"})
	if err != nil {
		t.Fatalf("CreateLead: %v", err)
	}
	svc.AnnounceCapturedLead(ctx, business, lead)
	inbox.take()
	if _, err := svc.UpdateLeads(ctx, business, actor, domain.BulkLeadUpdate{IDs: []int64{lead.ID}, AssignTo: ptr(actor)}); err != nil {
		t.Fatalf("UpdateLeads: %v", err)
	}
	if !inbox.cleared(domain.NoticeLead, lead.ID, 0) {
		t.Fatal("taking captured leads in bulk left their calls open")
	}
}
