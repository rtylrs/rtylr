package main

import (
	"encoding/json"
	"fmt"
	stdhttp "net/http"
	"net/http/httptest"
	"slices"
	"strconv"
	"strings"
	"testing"
	"time"
)

// rolePeople signs people in with the roles the database gives them, so a
// request passes the same path policy and handler checks as in production.
type rolePeople struct {
	*caretRoutes
	owner rolePerson
}

type rolePerson struct {
	userID     int64
	email      string
	businessID int64
}

func newRolePeople(t *testing.T) *rolePeople {
	t.Helper()
	c := newCaretRoutes(t)
	var email string
	if err := c.db.QueryRow(`SELECT email FROM users WHERE id = ?`, c.userID).Scan(&email); err != nil {
		t.Fatalf("read owner: %v", err)
	}
	return &rolePeople{caretRoutes: c, owner: rolePerson{c.userID, email, caretTaskBusiness}}
}

// person adds a member of a business. memberType is admin or member, and
// roleKeys are built-in roles, each of which also gives its app.
func (p *rolePeople) person(businessID int64, memberType string, roleKeys ...string) rolePerson {
	p.t.Helper()
	exec := func(query string, args ...any) int64 {
		p.t.Helper()
		res, err := p.db.Exec(query, args...)
		if err != nil {
			p.t.Fatalf("seed %q: %v", query, err)
		}
		id, _ := res.LastInsertId()
		return id
	}
	email := fmt.Sprintf("role-person-%d@example.test", time.Now().UnixNano())
	userID := exec(`INSERT INTO users (full_name, email, password_hash, business_id) VALUES ('Role Person', ?, 'hash', ?)`, email, businessID)
	p.t.Cleanup(func() {
		for _, query := range []string{
			"DELETE FROM authorization_role_assignments WHERE user_id = ?",
			"DELETE FROM authorization_license_assignments WHERE user_id = ?",
			"DELETE FROM authorization_business_members WHERE user_id = ?",
			"DELETE FROM user_provisioning_states WHERE user_id = ?",
			"DELETE FROM users WHERE id = ?",
		} {
			if _, err := p.db.Exec(query, userID); err != nil {
				p.t.Errorf("cleanup %q: %v", query, err)
			}
		}
	})
	exec(`INSERT INTO authorization_business_members (business_id, user_id, member_type, status) VALUES (?, ?, ?, 'active')`, businessID, userID, memberType)
	exec(`INSERT INTO user_provisioning_states (user_id, business_id, mode, state, email_verified, password_change_required, mfa_required, mfa_enrolled) VALUES (?, ?, 'invitation', 'active', TRUE, FALSE, FALSE, FALSE)`, userID, businessID)
	for _, roleKey := range roleKeys {
		app, _, _ := strings.Cut(roleKey, ".")
		exec(`INSERT INTO authorization_license_assignments (business_id, user_id, app_id, source, status) VALUES (?, ?, ?, 'explicit', 'active')`, businessID, userID, app)
		exec(`INSERT INTO authorization_role_assignments (business_id, user_id, app_id, role_id, source, status, is_primary)
			SELECT ?, ?, app_id, id, 'explicit', 'active', TRUE FROM authorization_roles WHERE business_id = 0 AND role_key = ?`, businessID, userID, roleKey)
	}
	return rolePerson{userID, email, businessID}
}

// as sends one request as that person.
func (p *rolePeople) as(who rolePerson, method, path string, body any) *httptest.ResponseRecorder {
	p.t.Helper()
	p.signIn(who.userID, who.email, who.businessID)
	raw := ""
	if body != nil {
		encoded, err := json.Marshal(body)
		if err != nil {
			p.t.Fatal(err)
		}
		raw = string(encoded)
	}
	req := httptest.NewRequest(method, path, strings.NewReader(raw))
	req.AddCookie(&stdhttp.Cookie{Name: "token", Value: p.token})
	req.Header.Set("Authorization", "Bearer "+p.token)
	req.Header.Set("X-Business-Id", strconv.FormatInt(who.businessID, 10))
	req.Header.Set("Content-Type", "application/json")
	rec := httptest.NewRecorder()
	p.handler.ServeHTTP(rec, req)
	return rec
}

// expect sends a request and checks whether the person is let in.
func (p *rolePeople) expect(name string, who rolePerson, method, path string, body any, allowed bool) *httptest.ResponseRecorder {
	p.t.Helper()
	rec := p.as(who, method, path, body)
	if allowed && rec.Code != stdhttp.StatusOK {
		p.t.Errorf("%s: %s %s = %d %s, want it allowed", name, method, path, rec.Code, rec.Body)
	}
	if !allowed && rec.Code != stdhttp.StatusForbidden {
		p.t.Errorf("%s: %s %s = %d %s, want 403", name, method, path, rec.Code, rec.Body)
	}
	return rec
}

func (p *rolePeople) exec(query string, args ...any) int64 {
	p.t.Helper()
	res, err := p.db.Exec(query, args...)
	if err != nil {
		p.t.Fatalf("seed %q: %v", query, err)
	}
	id, _ := res.LastInsertId()
	return id
}

// The stock transfer form needs the warehouse names, so anyone who sees stock
// or moves it reads the list. Changing a warehouse stays with managing them.
func TestWarehouseListOpensToPeopleWhoSeeStock(t *testing.T) {
	p := newRolePeople(t)
	warehouse := p.exec(`INSERT INTO erp_warehouses (owner_id, business_id, name, is_active) VALUES (?, ?, 'Roastery store', TRUE)`, caretTaskBusiness, caretTaskBusiness)
	p.exec(`INSERT INTO erp_warehouses (owner_id, business_id, name, is_active) VALUES (?, ?, 'Other cafe store', TRUE)`, caretOtherBusiness, caretOtherBusiness)
	t.Cleanup(func() {
		_, _ = p.db.Exec(`DELETE FROM erp_warehouses WHERE business_id IN (?, ?)`, caretTaskBusiness, caretOtherBusiness)
	})

	const list = "/erp/warehouse/v1/warehouses"
	input := map[string]any{"name": "New store", "is_active": true}
	one := fmt.Sprintf("%s/%d", list, warehouse)
	for _, tc := range []struct {
		name          string
		who           rolePerson
		reads, writes bool
	}{
		{"owner", p.owner, true, true},
		{"admin", p.person(caretTaskBusiness, "admin"), true, true},
		{"ERP Admin", p.person(caretTaskBusiness, "member", "erp.admin"), true, true},
		{"ERP Manager", p.person(caretTaskBusiness, "member", "erp.manager"), true, false},
		{"ERP Viewer", p.person(caretTaskBusiness, "member", "erp.viewer"), true, false},
		{"member without ERP", p.person(caretTaskBusiness, "member", "finance.viewer"), false, false},
	} {
		rec := p.expect(tc.name, tc.who, stdhttp.MethodGet, list, nil, tc.reads)
		if tc.reads && (!strings.Contains(rec.Body.String(), "Roastery store") || strings.Contains(rec.Body.String(), "Other cafe store")) {
			t.Errorf("%s: list = %s, want this business's warehouse only", tc.name, rec.Body)
		}
		p.expect(tc.name, tc.who, stdhttp.MethodPost, list, input, tc.writes)
		p.expect(tc.name, tc.who, stdhttp.MethodPut, one, map[string]any{"body": map[string]any{"name": "Roastery store", "is_active": true}}, tc.writes)
		if !tc.writes {
			p.expect(tc.name, tc.who, stdhttp.MethodDelete, one, nil, false)
		}
	}
	p.expect("owner", p.owner, stdhttp.MethodDelete, one, nil, true)
}

type cashFlowTotals struct {
	Inflows  float64 `json:"inflows"`
	Outflows float64 `json:"outflows"`
	Net      float64 `json:"net"`
}

type cashFlowDay struct {
	Date    string  `json:"date"`
	Inflow  float64 `json:"inflow"`
	Outflow float64 `json:"outflow"`
	Net     float64 `json:"net"`
}

// The Cash flow screen belongs to Finance, so it opens with the Finance
// reports permission, for a business with or without Insights. The figures are
// the ones Insights shows.
func TestFinanceCashFlowOpensWithReportsAndMatchesInsights(t *testing.T) {
	p := newRolePeople(t)
	owner := p.owner
	p.joinOtherBusiness()
	otherOwner := rolePerson{owner.userID, owner.email, caretOtherBusiness}
	businesses := []int64{caretTaskBusiness, caretOtherBusiness}
	t.Cleanup(func() {
		for _, businessID := range businesses {
			_, _ = p.db.Exec(`DELETE FROM finance_invoices WHERE business_id = ?`, businessID)
			_, _ = p.db.Exec(`DELETE FROM finance_expenses WHERE business_id = ?`, businessID)
		}
	})

	// More than 200 days of the year with a paid invoice, and one expense.
	now := time.Now().UTC()
	firstDay := time.Date(now.Year(), 1, 1, 0, 0, 0, 0, time.UTC)
	const paidDays = 230
	for i, businessID := range businesses {
		for day := range paidDays {
			date := firstDay.AddDate(0, 0, day).Format(time.DateOnly)
			p.exec(`INSERT INTO finance_invoices (owner_id, business_id, invoice_number, client_name, status, issue_date, due_date, paid_date, total) VALUES (?, ?, ?, 'Client', 'paid', ?, ?, ?, ?)`,
				businessID, businessID, fmt.Sprintf("CF-%d", day), date, date, date, 10*(i+1))
		}
		p.exec(`INSERT INTO finance_expenses (owner_id, business_id, description, amount, expense_date, status) VALUES (?, ?, 'Milk', 4.50, ?, 'approved')`,
			businessID, businessID, now.Format(time.DateOnly))
	}

	read := func(who rolePerson, period string) (cashFlowTotals, []cashFlowDay) {
		t.Helper()
		rec := p.expect("cash flow", who, stdhttp.MethodGet, "/finance/statement/v1/cash-flow/daily?period="+period, nil, true)
		var out struct {
			cashFlowTotals
			Days []cashFlowDay `json:"days"`
		}
		if err := json.Unmarshal(rec.Body.Bytes(), &out); err != nil {
			t.Fatalf("finance cash flow = %s", rec.Body)
		}
		return out.cashFlowTotals, out.Days
	}
	for _, who := range []rolePerson{owner, otherOwner} {
		for _, period := range []string{"month", "quarter", "year"} {
			totals, days := read(who, period)
			rec := p.expect("insights", who, stdhttp.MethodGet, "/insights/financial/v1/cash-flow?period="+period, nil, true)
			var insights struct {
				Analytics struct {
					cashFlowTotals
					Trend []cashFlowDay `json:"trend"`
				} `json:"analytics"`
			}
			if err := json.Unmarshal(rec.Body.Bytes(), &insights); err != nil {
				t.Fatalf("insights cash flow = %s", rec.Body)
			}
			if totals != insights.Analytics.cashFlowTotals || !slices.Equal(days, insights.Analytics.Trend) {
				t.Errorf("business %d, %s: Finance has %+v over %d days, Insights %+v over %d", who.businessID, period, totals, len(days), insights.Analytics.cashFlowTotals, len(insights.Analytics.Trend))
			}
		}
	}
	for who, perDay := range map[rolePerson]float64{owner: 10, otherOwner: 20} {
		if totals, _ := read(who, "year"); totals.Inflows != paidDays*perDay || totals.Outflows != 4.5 {
			t.Errorf("business %d: year = %+v, want %v in and 4.5 out", who.businessID, totals, paidDays*perDay)
		}
	}

	for _, tc := range []struct {
		name              string
		who               rolePerson
		finance, insights bool
	}{
		{"admin", p.person(caretTaskBusiness, "admin"), true, true},
		{"Finance Manager", p.person(caretTaskBusiness, "member", "finance.manager"), true, false},
		{"Finance Viewer", p.person(caretTaskBusiness, "member", "finance.viewer"), true, false},
		{"member without Finance", p.person(caretTaskBusiness, "member", "erp.viewer"), false, false},
	} {
		p.expect(tc.name, tc.who, stdhttp.MethodGet, "/finance/statement/v1/cash-flow/daily?period=month", nil, tc.finance)
		p.expect(tc.name, tc.who, stdhttp.MethodGet, "/insights/financial/v1/cash-flow?period=month", nil, tc.insights)
	}
	if rec := p.as(owner, stdhttp.MethodGet, "/finance/statement/v1/cash-flow/daily?period=decade", nil); rec.Code != stdhttp.StatusBadRequest {
		t.Errorf("unknown period = %d %s, want 400", rec.Code, rec.Body)
	}
}

// The Tax rates screen lists and adds rates, and the business tax setting sits
// behind the same permission. A Finance Manager runs both.
func TestTaxRatesOpenToFinanceManagers(t *testing.T) {
	p := newRolePeople(t)
	t.Cleanup(func() { _, _ = p.db.Exec(`DELETE FROM finance_tax_config WHERE business_id = ?`, caretTaskBusiness) })

	const rates, setting = "/finance/report/v1/tax-config", "/finance/tax/v1/tax"
	for _, tc := range []struct {
		name          string
		who           rolePerson
		allowed, read bool
	}{
		{"owner", p.owner, true, true},
		{"admin", p.person(caretTaskBusiness, "admin"), true, true},
		{"Finance Admin", p.person(caretTaskBusiness, "member", "finance.admin"), true, true},
		{"Finance Manager", p.person(caretTaskBusiness, "member", "finance.manager"), true, true},
		{"Finance Viewer", p.person(caretTaskBusiness, "member", "finance.viewer"), false, true},
		{"member without Finance", p.person(caretTaskBusiness, "member", "recruit.admin"), false, false},
	} {
		p.expect(tc.name, tc.who, stdhttp.MethodPost, rates, map[string]any{"name": "VAT for " + tc.name, "rate": 11, "type": "vat"}, tc.allowed)
		p.expect(tc.name, tc.who, stdhttp.MethodGet, rates, nil, tc.allowed)
		p.expect(tc.name, tc.who, stdhttp.MethodPut, setting, map[string]any{"tax_name": "VAT", "tax_rate": 11, "is_active": true}, tc.allowed)
		p.expect(tc.name, tc.who, stdhttp.MethodGet, setting, nil, tc.allowed)
		// The tax report itself stays with the reports permission.
		p.expect(tc.name, tc.who, stdhttp.MethodGet, "/finance/report/v1/tax?period=month&date=2026-12-01", nil, tc.read)
	}
}

func (p *rolePeople) createCareer(name string, who rolePerson, published, allowed bool) int64 {
	p.t.Helper()
	rec := p.expect(name, who, stdhttp.MethodPost, "/recruit/careers", map[string]any{"title": "Barista", "slug": fmt.Sprintf("barista-%d", time.Now().UnixNano()), "details": "Make coffee", "is_published": published}, allowed)
	var out struct {
		Career struct {
			ID          int64 `json:"id"`
			IsPublished bool  `json:"is_published"`
		} `json:"career"`
	}
	if allowed && (json.Unmarshal(rec.Body.Bytes(), &out) != nil || out.Career.ID == 0 || out.Career.IsPublished != published) {
		p.t.Errorf("%s: created = %s, want a posting with is_published %v", name, rec.Body, published)
	}
	return out.Career.ID
}

// A recruiter writes postings and leaves them as drafts. Publishing, changing
// a live posting, archiving and the look of the careers site stay with the
// people who manage postings.
func TestRecruitersDraftPostingsAndManagersPublishThem(t *testing.T) {
	p := newRolePeople(t)
	t.Cleanup(func() {
		for _, table := range []string{"careers_form_fields", "careers_sections", "careers_customizations", "careers"} {
			if _, err := p.db.Exec("DELETE FROM "+table+" WHERE business_id = ?", caretTaskBusiness); err != nil {
				t.Errorf("cleanup %s: %v", table, err)
			}
		}
	})

	const careers, fields = "/recruit/careers", "/recruit/form-fields"
	edit := func(id int64, published bool) map[string]any {
		return map[string]any{"id": id, "title": "Head barista", "slug": fmt.Sprintf("head-barista-%d", time.Now().UnixNano()), "details": "Lead the bar", "is_published": published}
	}
	for _, tc := range []struct {
		name                          string
		who                           rolePerson
		view, create, manage, publish bool
	}{
		{"owner", p.owner, true, true, true, true},
		{"admin", p.person(caretTaskBusiness, "admin"), true, true, true, true},
		{"Recruit Admin", p.person(caretTaskBusiness, "member", "recruit.admin"), true, true, true, true},
		{"Recruit Manager", p.person(caretTaskBusiness, "member", "recruit.manager"), true, true, true, true},
		{"Recruiter", p.person(caretTaskBusiness, "member", "recruit.recruiter"), true, true, false, false},
		{"Recruit Viewer", p.person(caretTaskBusiness, "member", "recruit.viewer"), true, false, false, false},
		{"member without Recruit", p.person(caretTaskBusiness, "member", "finance.viewer"), false, false, false, false},
	} {
		draft := p.createCareer("owner", p.owner, false, true)
		live := p.createCareer("owner", p.owner, true, true)

		p.expect(tc.name+" list", tc.who, stdhttp.MethodGet, careers, nil, tc.view)
		p.createCareer(tc.name+" create a draft", tc.who, false, tc.create)
		p.createCareer(tc.name+" create live", tc.who, true, tc.publish)

		// Questions on the application form belong to the posting.
		rec := p.expect(tc.name+" add a question", tc.who, stdhttp.MethodPost, fields, map[string]any{"career_id": draft, "kind": "text", "label": "Why us?"}, tc.create)
		if tc.create {
			var out struct {
				Field struct {
					ID int64 `json:"id"`
				} `json:"field"`
			}
			if err := json.Unmarshal(rec.Body.Bytes(), &out); err != nil || out.Field.ID == 0 {
				t.Fatalf("%s: field = %s", tc.name, rec.Body)
			}
			p.expect(tc.name+" change a question", tc.who, stdhttp.MethodPut, fields, map[string]any{"id": out.Field.ID, "career_id": draft, "kind": "text", "label": "Why coffee?"}, true)
			p.expect(tc.name+" remove a question", tc.who, stdhttp.MethodDelete, fields, map[string]any{"id": out.Field.ID}, true)
		}
		liveField := p.exec(`INSERT INTO careers_form_fields (career_id, owner_id, business_id, kind, label, required, position) VALUES (?, ?, ?, 'text', 'Live question', FALSE, 1)`, live, caretTaskBusiness, caretTaskBusiness)
		p.expect(tc.name+" add a question to a live posting", tc.who, stdhttp.MethodPost, fields, map[string]any{"career_id": live, "kind": "text", "label": "Why us?"}, tc.manage)
		p.expect(tc.name+" change a live question", tc.who, stdhttp.MethodPut, fields, map[string]any{"id": liveField, "career_id": draft, "kind": "text", "label": "Changed"}, tc.manage)
		p.expect(tc.name+" remove a live question", tc.who, stdhttp.MethodDelete, fields, map[string]any{"id": liveField}, tc.manage)

		p.expect(tc.name+" edit a draft", tc.who, stdhttp.MethodPut, careers, edit(draft, false), tc.create)
		p.expect(tc.name+" take a posting offline", tc.who, stdhttp.MethodPut, careers, edit(live, false), tc.manage)
		p.expect(tc.name+" publish", tc.who, stdhttp.MethodPut, careers, edit(draft, true), tc.publish)

		p.expect(tc.name+" archive", tc.who, stdhttp.MethodDelete, careers, map[string]any{"id": draft}, tc.manage)
		p.expect(tc.name+" branding", tc.who, stdhttp.MethodPut, "/recruit/customization", map[string]any{"slug": "two-shots", "brand_name": "Two Shots"}, tc.manage)
		p.expect(tc.name+" page section", tc.who, stdhttp.MethodPost, "/recruit/sections", map[string]any{"kind": "text", "title": "About", "content": "Hi"}, tc.manage)
	}

	// A refused edit left the live posting live, and another business's draft
	// stays out of reach.
	recruiter := p.person(caretTaskBusiness, "member", "recruit.recruiter")
	live := p.createCareer("owner", p.owner, true, true)
	p.expect("Recruiter edit live", recruiter, stdhttp.MethodPut, careers, edit(live, false), false)
	var title string
	var published bool
	if err := p.db.QueryRow(`SELECT title, is_published FROM careers WHERE id = ?`, live).Scan(&title, &published); err != nil || title != "Barista" || !published {
		t.Errorf("live posting after a refused edit = %q, published %v (%v)", title, published, err)
	}
	foreign := p.exec(`INSERT INTO careers (owner_id, business_id, title, slug, details, is_active, is_published) VALUES (?, ?, 'Elsewhere', 'elsewhere', 'x', TRUE, FALSE)`, caretOtherBusiness, caretOtherBusiness)
	t.Cleanup(func() { _, _ = p.db.Exec(`DELETE FROM careers WHERE business_id = ?`, caretOtherBusiness) })
	if rec := p.as(recruiter, stdhttp.MethodPut, careers, edit(foreign, false)); rec.Code != stdhttp.StatusNotFound {
		t.Errorf("another business's draft = %d %s, want 404", rec.Code, rec.Body)
	}
}

// A recruiter's draft may carry the address of a live posting. Candidates keep
// reading and applying to the live one, whichever of the two is older.
func TestRecruiterDraftLeavesTheLivePostingAlone(t *testing.T) {
	p := newRolePeople(t)
	t.Cleanup(func() {
		for _, table := range []string{"careers_submissions", "careers_form_fields", "careers_customizations", "careers"} {
			if _, err := p.db.Exec("DELETE FROM "+table+" WHERE business_id = ?", caretTaskBusiness); err != nil {
				t.Errorf("cleanup %s: %v", table, err)
			}
		}
	})
	brand := fmt.Sprintf("draft-address-%d", time.Now().UnixNano())
	p.expect("branding", p.owner, stdhttp.MethodPut, "/recruit/customization", map[string]any{"slug": brand, "brand_name": "Two Shots"}, true)

	save := func(t *testing.T, who rolePerson, method string, body map[string]any) int64 {
		t.Helper()
		rec := p.expect("save posting", who, method, "/recruit/careers", body, true)
		var out struct {
			Career struct {
				ID int64 `json:"id"`
			} `json:"career"`
		}
		if err := json.Unmarshal(rec.Body.Bytes(), &out); err != nil {
			t.Fatalf("posting = %s", rec.Body)
		}
		return out.Career.ID
	}
	posting := func(slug string, published bool) map[string]any {
		return map[string]any{"title": "Barista", "slug": slug, "details": "Pull shots", "is_published": published}
	}
	ask := func(who rolePerson, career int64, label string) {
		p.expect("add a question", who, stdhttp.MethodPost, "/recruit/form-fields", map[string]any{"career_id": career, "kind": "text", "label": label}, true)
	}
	// A candidate is not signed in.
	candidate := func(t *testing.T, method, path string, body, into any) {
		t.Helper()
		raw, err := json.Marshal(body)
		if err != nil {
			t.Fatal(err)
		}
		req := httptest.NewRequest(method, path, strings.NewReader(string(raw)))
		req.Header.Set("Content-Type", "application/json")
		rec := httptest.NewRecorder()
		p.handler.ServeHTTP(rec, req)
		if rec.Code != stdhttp.StatusOK {
			t.Fatalf("candidate %s %s = %d %s", method, path, rec.Code, rec.Body)
		}
		if err := json.Unmarshal(rec.Body.Bytes(), into); err != nil {
			t.Fatalf("candidate %s = %s", path, rec.Body)
		}
	}

	for _, tc := range []struct {
		name string
		// draft makes the recruiter's draft around the live posting.
		draft func(t *testing.T, who rolePerson, slug string, publish func()) int64
	}{
		{"draft made first", func(t *testing.T, who rolePerson, slug string, publish func()) int64 {
			id := save(t, who, stdhttp.MethodPost, posting(slug, false))
			p.exec(`UPDATE careers SET created_at = NOW() - INTERVAL 2 DAY WHERE id = ? AND business_id = ?`, id, caretTaskBusiness)
			publish()
			return id
		}},
		{"draft made later", func(t *testing.T, who rolePerson, slug string, publish func()) int64 {
			publish()
			p.exec(`UPDATE careers SET created_at = NOW() - INTERVAL 2 DAY WHERE slug = ? AND business_id = ?`, slug, caretTaskBusiness)
			return save(t, who, stdhttp.MethodPost, posting(slug, false))
		}},
		{"draft given the address later", func(t *testing.T, who rolePerson, slug string, publish func()) int64 {
			id := save(t, who, stdhttp.MethodPost, posting(slug+"-draft", false))
			publish()
			edit := posting(slug, false)
			edit["id"] = id
			save(t, who, stdhttp.MethodPut, edit)
			return id
		}},
	} {
		t.Run(tc.name, func(t *testing.T) {
			recruiter := p.person(caretTaskBusiness, "member", "recruit.recruiter")
			slug := fmt.Sprintf("barista-%d", time.Now().UnixNano())
			var live int64
			draft := tc.draft(t, recruiter, slug, func() {
				live = save(t, p.owner, stdhttp.MethodPost, posting(slug, true))
			})
			var sameAddress int
			if err := p.db.QueryRow(`SELECT COUNT(*) FROM careers WHERE business_id = ? AND slug = ?`, caretTaskBusiness, slug).Scan(&sameAddress); err != nil || sameAddress != 2 {
				t.Fatalf("postings with the address = %d (%v), want the draft and the live one", sameAddress, err)
			}
			ask(p.owner, live, "Live question")
			ask(recruiter, draft, "Draft question")

			var page struct {
				Career struct {
					ID int64 `json:"id"`
				} `json:"career"`
				Fields []struct {
					Label string `json:"label"`
				} `json:"fields"`
			}
			candidate(t, stdhttp.MethodGet, "/recruit/public/career?slug="+brand+"&career_slug="+slug, nil, &page)
			if page.Career.ID != live || len(page.Fields) != 1 || page.Fields[0].Label != "Live question" {
				t.Errorf("page = %+v, want live posting %d with its own question", page, live)
			}

			var list struct {
				Careers []struct {
					ID int64 `json:"id"`
				} `json:"careers"`
			}
			candidate(t, stdhttp.MethodGet, "/recruit/public/careers?slug="+brand, nil, &list)
			var listed []int64
			for _, career := range list.Careers {
				listed = append(listed, career.ID)
			}
			if !slices.Contains(listed, live) || slices.Contains(listed, draft) {
				t.Errorf("list = %v, want live posting %d and not draft %d", listed, live, draft)
			}

			var sent struct {
				ID int64 `json:"id"`
			}
			candidate(t, stdhttp.MethodPost, "/recruit/public/apply", map[string]any{
				"slug": brand, "career_slug": slug, "candidate_name": "Maya Test", "email": "maya@example.test",
			}, &sent)
			var applied int64
			if err := p.db.QueryRow(`SELECT career_id FROM careers_submissions WHERE id = ?`, sent.ID).Scan(&applied); err != nil || applied != live {
				t.Errorf("application went to posting %d (%v), want %d", applied, err, live)
			}
		})
	}
}
