package application

import (
	"testing"

	"github.com/voxire/onion/internal/modules/notifications/internal/domain"
)

func TestFollowerAndKeywordSentences(t *testing.T) {
	cases := []struct {
		lang, eventType, title, body, want string
	}{
		{"en", "flow.task.keyword", "fridge", "The fridge is warm", "Rana wrote “fridge” in Order stock"},
		{"en", "flow.task.reassigned", "Task reassigned", "Karim Saleh", "Rana gave Order stock to Karim Saleh"},
		{"en", "flow.task.due_changed", "Due date changed", "2026-12-04", "Rana moved the due date of Order stock to Dec 4"},
		{"en", "flow.task.due_changed", "Due date changed", "", "Rana removed the due date of Order stock"},
		{"fr", "flow.task.due_changed", "Due date changed", "2026-12-04", "Rana a déplacé l’échéance de Order stock au 4 déc."},
		{"ar", "flow.task.due_changed", "Due date changed", "2026-12-04", "تغيير موعد Order stock إلى 4 ديسمبر من Rana"},
	}
	for _, tc := range cases {
		_, plain := copyFor(tc.lang).sentence(tc.eventType, tc.title, tc.body, 7, "Rana", "Order stock")
		if plain != tc.want {
			t.Errorf("%s %s: %q, want %q", tc.lang, tc.eventType, plain, tc.want)
		}
	}
	if quote("flow.task.keyword", "The fridge is warm") != "The fridge is warm" {
		t.Error("a keyword email leaves out the comment")
	}
}

func TestEveryCatalogueEventHasALabel(t *testing.T) {
	for lang, c := range emailCopies {
		for _, event := range domain.Catalog {
			if c.events[event.Type] == "" {
				t.Errorf("%s has no label for %s", lang, event.Type)
			}
		}
	}
}

func TestBusinessAppSentences(t *testing.T) {
	cases := []struct {
		lang, eventType, body, subject, want string
	}{
		{"en", "hr.leave.requested", "2026-12-04/2026-12-06", "Annual leave", "Rana asked for Annual leave, Dec 4 – Dec 6"},
		{"en", "hr.leave.approved", "2026-12-04/2026-12-04", "Annual leave", "Rana approved your Annual leave, Dec 4"},
		{"en", "hr.leave.rejected", "2026-12-04/2026-12-06\nShort that week", "Annual leave", "Rana declined your Annual leave, Dec 4 – Dec 6"},
		{"ar", "hr.leave.rejected", "2026-12-04/2026-12-06\nShort that week", "Annual leave", "رفض Annual leave (4 ديسمبر – 6 ديسمبر) من Rana"},
		{"fr", "hr.leave.requested", "2026-12-04/2026-12-06", "Congé annuel", "Rana demande Congé annuel, 4 déc. – 6 déc."},
		{"en", "finance.invoice.overdue", "1250.5 USD", "INV-0042", "INV-0042 is overdue, 1,250.50 USD still due"},
		{"en", "finance.invoice.payment_received", "300.00 USD", "INV-0042", "Rana recorded a payment of 300.00 USD on INV-0042"},
		{"ar", "finance.invoice.overdue", "1250.5 USD", "INV-0042", "تأخّر سداد INV-0042، والمبلغ المستحق 1,250.50 USD"},
		{"en", "crm.lead.assigned", "", "Cedar Café", "Rana assigned you the lead Cedar Café"},
		{"ar", "crm.deal.assigned", "", "Cedar Café", "صفقة مسندة إليك من Rana: Cedar Café"},
		{"en", "crm.deal.stage_changed", "Proposal", "Cedar Café", "Rana moved Cedar Café to Proposal"},
		{"fr", "crm.lead.assigned", "", "Cedar Café", "Rana vous a confié le prospect Cedar Café"},
		{"en", "crm.lead.imported", "37", "leads.csv", "Rana imported leads for you from leads.csv: 37"},
		{"ar", "crm.lead.imported", "37", "leads.csv", "عملاء محتملون مستوردون لك من leads.csv بواسطة Rana: 37"},
		{"fr", "crm.lead.imported", "37", "leads.csv", "Rana a importé des prospects pour vous depuis leads.csv : 37"},
		{"en", "crm.lead.captured", "Website", "Cedar Café", "New lead from Website: Cedar Café"},
		{"ar", "crm.lead.captured", "Website", "Cedar Café", "عميل محتمل جديد من Website: Cedar Café"},
	}
	for _, tc := range cases {
		_, plain := copyFor(tc.lang).sentence(tc.eventType, "Title", tc.body, 7, "Rana", tc.subject)
		if plain != tc.want {
			t.Errorf("%s %s: %q, want %q", tc.lang, tc.eventType, plain, tc.want)
		}
	}
	// A task assignment still reads as one.
	if _, plain := copyFor("ar").sentence("flow.task.assigned", "Title", "", 7, "Rana", "Order stock"); plain != "مهمة مسندة إليك من Rana: Order stock" {
		t.Errorf("task assignment: %q", plain)
	}
	if got := quote("hr.leave.rejected", "2026-12-04/2026-12-06\nShort that week"); got != "Short that week" {
		t.Errorf("declined leave quotes %q, want the reason", got)
	}
	if got := quote("hr.leave.approved", "2026-12-04/2026-12-06"); got != "" {
		t.Errorf("approved leave quotes %q", got)
	}
}

func TestMoney(t *testing.T) {
	for in, want := range map[string]string{
		"1250.5 USD": "1,250.50 USD", "0 LBP": "0.00 LBP", "1234567.891 EUR": "1,234,567.89 EUR",
		"-20 USD": "-20.00 USD", "12": "12.00", "abc USD": "abc USD",
	} {
		if got := money(in); got != want {
			t.Errorf("money(%q) = %q, want %q", in, got, want)
		}
	}
}

func TestRecruitApplicationReceivedCatalogAndCopy(t *testing.T) {
	entry, ok := domain.CatalogEntry("recruit.application.received")
	if !ok {
		t.Fatal("recruit.application.received missing from domain.Catalog")
	}
	if entry.App != "recruit" {
		t.Fatalf("App = %q, want recruit", entry.App)
	}
	if !entry.Defaults[domain.ChannelInApp] || !entry.Defaults[domain.ChannelEmail] || entry.Defaults[domain.ChannelPush] {
		t.Fatalf("Defaults = %+v, want in_app=true email=true push=false", entry.Defaults)
	}

	cases := []struct {
		lang, app, want string
	}{
		{"en", "Recruit", "New application for Barista: Maya Haddad"},
		{"fr", "Recrutement", "Nouvelle candidature pour Barista\u00a0: Maya Haddad"},
		{"ar", "التوظيف", "طلب توظيف جديد لوظيفة Barista: Maya Haddad"},
	}
	for _, tc := range cases {
		c := copyFor(tc.lang)
		if c.apps["recruit"] != tc.app {
			t.Errorf("%s apps[recruit] = %q, want %q", tc.lang, c.apps["recruit"], tc.app)
		}
		if c.events["recruit.application.received"] == "" {
			t.Errorf("%s missing event label for recruit.application.received", tc.lang)
		}
		_, plain := c.sentence("recruit.application.received", "New application", "Maya Haddad", 0, "", "Barista")
		if plain != tc.want {
			t.Errorf("%s sentence = %q, want %q", tc.lang, plain, tc.want)
		}
	}
}
