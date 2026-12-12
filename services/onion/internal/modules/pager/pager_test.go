package pager

import (
	"context"
	"errors"
	"fmt"
	"net/http"
	"net/http/httptest"
	"slices"
	"sort"
	"strings"
	"sync"
	"testing"
	"time"

	"github.com/voxire/onion/internal/modules/organization/business"
	"github.com/voxire/onion/internal/modules/pager/internal/application"
	"github.com/voxire/onion/internal/modules/pager/internal/domain"
	moduleinfra "github.com/voxire/onion/internal/modules/pager/internal/infrastructure"
	authPkg "github.com/voxire/onion/internal/platform/auth"
	serverhttp "github.com/voxire/onion/internal/platform/server/http"
	"github.com/voxire/onion/internal/testutil"
)

func TestScanOpensAnUnlabelledTicketTheBoardShowsAtOnce(t *testing.T) {
	eachBackend(t, func(h *harness) {
		h.enable(h.a)

		scan := h.want(h.scan(h.a), http.StatusOK, "")
		code := scan.text("code")
		if !isMatchNumber(code, 3) || scan.body["word"] != nil || scan.body["color"] != nil ||
			scan.text("status") != domain.StatusWaiting {
			h.Fatalf("scan = %v", scan.body)
		}

		// The very next board poll has the phone, before anyone touches it.
		open := h.open(h.a)
		if len(open) != 1 || open[0]["code"] != code || open[0]["label"] != nil ||
			open[0]["status"] != domain.StatusWaiting || open[0]["created_at"] != "2026-11-19T12:00:00.000Z" {
			h.Fatalf("board after a scan = %v", open)
		}
		// The phone shows the code and no queue position until it has a label.
		followed := h.want(h.publicTicket(scan.text("public_token")), http.StatusOK, "")
		if followed.text("code") != code || followed.text("label") != "" || followed.body["ahead"] != nil {
			h.Fatalf("phone before labelling = %v", followed.body)
		}
	})
}

// Every phone waiting to be labelled shows its own number, up to the venue's
// cap of open unlabelled tickets, and labelling a phone frees its number.
func TestScanGivesEveryWaitingPhoneItsOwnNumber(t *testing.T) {
	eachBackend(t, func(h *harness) {
		h.enable(h.a)
		h.enable(h.b)
		seen := map[string]bool{}
		for i := range domain.MaxOpenUnlabelledTickets {
			code := h.want(h.scan(h.a), http.StatusOK, "").text("code")
			if !isMatchNumber(code, 3) || seen[code] {
				h.Fatalf("scan %d shows %q: want a three digit number no other waiting phone shows", i+1, code)
			}
			seen[code] = true
		}
		// Another venue draws from its own numbers.
		if code := h.want(h.scan(h.b), http.StatusOK, "").text("code"); !isMatchNumber(code, 3) {
			h.Fatalf("other venue shows %q", code)
		}

		// Labelling a phone frees its number; the board stops showing it.
		first := h.open(h.a)[0]
		labelled := h.want(h.label(h.a.member, first["id"], "42"), http.StatusOK, "").ticket()
		if labelled["code"] != nil {
			h.Fatalf("labelled ticket still shows its code: %v", labelled)
		}
		next := h.want(h.scan(h.a), http.StatusOK, "").text("code")
		freed, _ := first["code"].(string)
		delete(seen, freed)
		if !isMatchNumber(next, 3) || seen[next] {
			h.Fatalf("after labelling, the next phone shows %q", next)
		}
	})
}

// Phones that scanned before the numbers keep their word or two character
// code, in capitals, until they are labelled or expire.
func TestTicketsFromBeforeTheNumbersStillShowTheirCode(t *testing.T) {
	eachBackend(t, func(h *harness) {
		h.enable(h.a)
		oldCode := h.legacyTicket(h.a, "match_code", "A7")
		oldWord := h.legacyTicket(h.a, "match_word", "panda2")

		shown := map[string]bool{}
		for _, ticket := range h.open(h.a) {
			code, _ := ticket["code"].(string)
			shown[code] = true
		}
		if len(shown) != 2 || !shown["A7"] || !shown["PANDA2"] {
			h.Fatalf("board with old tickets = %v", h.open(h.a))
		}
		for token, want := range map[string]string{oldCode: "A7", oldWord: "PANDA2"} {
			phone := h.want(h.publicTicket(token), http.StatusOK, "")
			if phone.text("code") != want || phone.body["word"] != nil || phone.text("status") != domain.StatusWaiting {
				h.Fatalf("old phone = %v, want code %s", phone.body, want)
			}
		}

		// New phones get numbers beside them, and they are labelled as before.
		if code := h.want(h.scan(h.a), http.StatusOK, "").text("code"); !isMatchNumber(code, 3) {
			h.Fatalf("scan beside old tickets shows %q", code)
		}
		for _, ticket := range h.open(h.a) {
			if ticket["code"] == "PANDA2" {
				h.want(h.label(h.a.member, ticket["id"], "42"), http.StatusOK, "")
			}
		}
		if phone := h.want(h.publicTicket(oldWord), http.StatusOK, ""); phone.text("label") != "42" || phone.body["code"] != nil {
			h.Fatalf("old phone after labelling = %v", phone.body)
		}
	})
}

func TestCashierLabelsAPhoneWithANumberOrAName(t *testing.T) {
	eachBackend(t, func(h *harness) {
		h.enable(h.a)
		token, ticket := h.scanned(h.a)

		// Either mode, the default: Arabic-Indic digits are a number.
		labelled := h.want(h.label(h.a.member, ticket["id"], " ٤٢ "), http.StatusOK, "").ticket()
		if labelled["label"] != "42" || labelled["label_kind"] != domain.LabelNumber || labelled["code"] != nil {
			h.Fatalf("labelled = %v", labelled)
		}
		phone := h.want(h.publicTicket(token), http.StatusOK, "")
		if phone.text("label") != "42" || phone.text("label_kind") != domain.LabelNumber || phone.body["code"] != nil {
			h.Fatalf("phone after labelling = %v", phone.body)
		}

		// A typo is fixed by labelling again while the order is waiting.
		fixed := h.want(h.label(h.a.member, ticket["id"], "  Sara   Haddad "), http.StatusOK, "").ticket()
		if fixed["label"] != "Sara Haddad" || fixed["label_kind"] != domain.LabelName {
			h.Fatalf("relabelled = %v", fixed)
		}

		// Names repeat; an open number belongs to one ticket.
		_, second := h.scanned(h.a)
		h.want(h.label(h.a.member, second["id"], "Sara Haddad"), http.StatusOK, "")
		_, third := h.scanned(h.a)
		h.want(h.label(h.a.member, third["id"], "17"), http.StatusOK, "")
		_, fourth := h.scanned(h.a)
		h.want(h.label(h.a.member, fourth["id"], "17"), http.StatusConflict, "label_taken")
		// The refused ticket is still waiting for a label, code and all.
		for _, open := range h.open(h.a) {
			if open["id"] == fourth["id"] && (open["label"] != nil || open["code"] == nil) {
				h.Fatalf("a refused label changed the ticket: %v", open)
			}
		}

		for _, bad := range []string{"   ", strings.Repeat("x", 41), "Sara\u0000"} {
			h.want(h.label(h.a.member, fourth["id"], bad), http.StatusBadRequest, "invalid_label")
		}

		// Number mode refuses a name; name mode keeps digits as a name, which
		// may repeat an open number.
		h.labelMode(h.a, domain.LabelModeNumber)
		h.want(h.label(h.a.member, fourth["id"], "Sara"), http.StatusBadRequest, "invalid_label")
		h.want(h.label(h.a.member, fourth["id"], "a18"), http.StatusOK, "")
		h.labelMode(h.a, domain.LabelModeName)
		named := h.want(h.label(h.a.member, fourth["id"], "17"), http.StatusOK, "").ticket()
		if named["label"] != "17" || named["label_kind"] != domain.LabelName {
			h.Fatalf("name mode label = %v", named)
		}

		// Once ready, the label stays as it is.
		h.want(h.move(h.a.member, third["id"], "ready"), http.StatusOK, "")
		h.want(h.label(h.a.member, third["id"], "18"), http.StatusConflict, "invalid_transition")
		h.want(h.label(h.a.member, 999999999, "18"), http.StatusNotFound, "ticket_not_found")
	})
}

func TestOnlyALabelledTicketCanBeReady(t *testing.T) {
	eachBackend(t, func(h *harness) {
		h.enable(h.a)
		_, ticket := h.scanned(h.a)
		h.want(h.move(h.a.member, ticket["id"], "ready"), http.StatusConflict, "invalid_transition")
		// A phone scanned by mistake can still be dismissed.
		h.want(h.move(h.a.member, ticket["id"], "collect"), http.StatusOK, "")
		if open := h.open(h.a); len(open) != 0 {
			h.Fatalf("a dismissed phone is still on the board: %v", open)
		}
	})
}

func TestUnlabelledTicketsExpireAfterFifteenMinutes(t *testing.T) {
	eachBackend(t, func(h *harness) {
		h.enable(h.a)
		token, ticket := h.scanned(h.a)
		_, kept := h.labelled(h.a, "42")

		h.clock.advance(domain.UnlabelledLifetime)
		if len(h.open(h.a)) != 2 || h.want(h.publicTicket(token), http.StatusOK, "").text("status") != domain.StatusWaiting {
			h.Fatal("an unlabelled ticket exactly 15 minutes old is not open any more")
		}

		h.clock.advance(time.Millisecond)
		if got := h.want(h.publicTicket(token), http.StatusOK, "").text("status"); got != domain.StatusExpired {
			h.Fatalf("unlabelled status past 15 minutes = %q, want expired", got)
		}
		if open := h.open(h.a); len(open) != 1 || open[0]["id"] != kept {
			h.Fatalf("board past 15 minutes = %v, want only the labelled order", open)
		}
		h.want(h.label(h.a.member, ticket["id"], "43"), http.StatusConflict, "invalid_transition")
		h.want(h.move(h.a.member, ticket["id"], "collect"), http.StatusConflict, "invalid_transition")

		// Its number is free for the next phone, and its phone stays expired.
		h.want(h.scan(h.a), http.StatusOK, "")
		if got := h.want(h.publicTicket(token), http.StatusOK, "").text("status"); got != domain.StatusExpired {
			h.Fatalf("the expired phone reads %q after the next scan", got)
		}
	})
}

func TestScanCapsTheOpenUnlabelledTickets(t *testing.T) {
	eachBackend(t, func(h *harness) {
		h.enable(h.a)
		h.enable(h.b)
		for i := range domain.MaxOpenUnlabelledTickets {
			if r := h.scan(h.a); r.status != http.StatusOK {
				h.Fatalf("scan %d = %d %v", i+1, r.status, r.body)
			}
		}
		h.want(h.scan(h.a), http.StatusTooManyRequests, "too_many_open_tickets")
		// Another venue has its own room.
		h.want(h.scan(h.b), http.StatusOK, "")

		// Labelling a phone makes room for the next.
		h.want(h.label(h.a.member, h.open(h.a)[0]["id"], "1"), http.StatusOK, "")
		h.want(h.scan(h.a), http.StatusOK, "")
		h.want(h.scan(h.a), http.StatusTooManyRequests, "too_many_open_tickets")

		// So does time.
		h.clock.advance(domain.UnlabelledLifetime + time.Second)
		h.want(h.scan(h.a), http.StatusOK, "")
	})
}

func TestPublicRoutesAnswerOnlyForAnEnabledVenue(t *testing.T) {
	eachBackend(t, func(h *harness) {
		venuePath := "/pager/v1/public/venues/" + h.a.slug
		h.want(h.call(nil, http.MethodGet, venuePath, ""), http.StatusNotFound, "venue_not_found")
		h.want(h.scan(h.a), http.StatusNotFound, "venue_not_found")
		h.want(h.call(nil, http.MethodGet, "/pager/v1/public/venues/no-such-place", ""), http.StatusNotFound, "venue_not_found")
		h.want(h.call(nil, http.MethodPost, "/pager/v1/public/venues/no-such-place/scan", ""), http.StatusNotFound, "venue_not_found")

		h.enable(h.a)
		found := h.want(h.call(nil, http.MethodGet, venuePath, ""), http.StatusOK, "")
		if found.text("name") != "Cedar Café" || found.body["enabled"] != true {
			h.Fatalf("venue = %v", found.body)
		}
		token := h.want(h.scan(h.a), http.StatusOK, "").text("public_token")
		h.want(h.publicTicket(token), http.StatusOK, "")

		// Switching the pager off hides the tickets already handed out.
		h.want(h.call(h.a.owner, http.MethodPut, "/pager/v1/settings", `{"enabled":false}`), http.StatusOK, "")
		h.want(h.publicTicket(token), http.StatusNotFound, "ticket_not_found")
		h.want(h.call(nil, http.MethodPost, "/pager/v1/public/tickets/"+token+"/acknowledge", ""), http.StatusNotFound, "ticket_not_found")
		if open := h.open(h.a); len(open) != 1 {
			h.Fatalf("board after the pager was switched off = %v", open)
		}
	})
}

// Business B's staff see and change nothing of business A's, and the business
// comes from who is signed in, never from the request.
func TestStaffRoutesAreScopedToTheCallersBusiness(t *testing.T) {
	eachBackend(t, func(h *harness) {
		h.enable(h.a)
		h.enable(h.b)
		_, oursID := h.labelled(h.a, "5")
		// The same number is open at both venues at once.
		_, theirsID := h.labelled(h.b, "5")
		_, unlabelled := h.scanned(h.a)
		ours := map[string]any{"id": oursID}
		theirs := map[string]any{"id": theirsID}

		ids := func(tickets []map[string]any) []any {
			out := make([]any, 0, len(tickets))
			for _, ticket := range tickets {
				out = append(out, ticket["id"])
			}
			return out
		}
		testutil.AssertTenantIsolation(h, ids(h.open(h.b)), []any{theirs["id"]}, []any{ours["id"], unlabelled["id"]})
		testutil.AssertTenantIsolation(h, ids(h.open(h.a)), []any{ours["id"], unlabelled["id"]}, []any{theirs["id"]})

		for _, action := range []string{"ready", "remind", "undo", "collect"} {
			h.want(h.move(h.b.member, ours["id"], action), http.StatusNotFound, "ticket_not_found")
		}
		// B's cashier cannot label a phone that scanned at A.
		h.want(h.label(h.b.member, unlabelled["id"], "9"), http.StatusNotFound, "ticket_not_found")
		h.want(h.label(h.b.member, ours["id"], "9"), http.StatusNotFound, "ticket_not_found")
		open := h.open(h.a)
		if len(open) != 2 || open[0]["status"] != domain.StatusWaiting || open[0]["label"] != "5" || open[1]["label"] != nil {
			h.Fatalf("business A's tickets after business B's attempts = %v", open)
		}

		// B's settings are B's alone.
		h.labelMode(h.a, domain.LabelModeName)
		if settings := h.call(h.b.member, http.MethodGet, "/pager/v1/settings", ""); settings.text("label_mode") != domain.LabelModeEither {
			h.Fatalf("business B reads business A's settings: %v", settings.body)
		}

		// No session, and a session whose membership no longer resolves.
		stranger := &authPkg.AuthUser{UserID: 1, BusinessID: h.a.businessID}
		for _, user := range []*authPkg.AuthUser{nil, stranger} {
			if r := h.call(user, http.MethodGet, "/pager/v1/tickets", ""); r.status != http.StatusForbidden {
				h.Fatalf("list without a membership = %d %v, want 403", r.status, r.body)
			}
			if r := h.move(user, ours["id"], "collect"); r.status != http.StatusForbidden {
				h.Fatalf("collect without a membership = %d %v, want 403", r.status, r.body)
			}
			if r := h.label(user, unlabelled["id"], "9"); r.status != http.StatusForbidden {
				h.Fatalf("label without a membership = %d %v, want 403", r.status, r.body)
			}
		}
	})
}

func TestOnlyOwnersAndAdminsChangeSettings(t *testing.T) {
	eachBackend(t, func(h *harness) {
		if r := h.call(h.a.member, http.MethodPut, "/pager/v1/settings", `{"enabled":true}`); r.status != http.StatusForbidden {
			h.Fatalf("member update = %d %v, want 403", r.status, r.body)
		}
		if r := h.want(h.call(h.a.member, http.MethodGet, "/pager/v1/settings", ""), http.StatusOK, ""); r.body["enabled"] == true {
			h.Fatalf("a refused update took effect: %v", r.body)
		}

		if r := h.call(h.a.member, http.MethodPut, "/pager/v1/settings", `{"label_mode":"name"}`); r.status != http.StatusForbidden {
			h.Fatalf("member label mode update = %d %v, want 403", r.status, r.body)
		}
		if r := h.want(h.call(h.a.member, http.MethodGet, "/pager/v1/settings", ""), http.StatusOK, ""); r.text("label_mode") != domain.LabelModeEither {
			h.Fatalf("default settings = %v, want label mode either", r.body)
		}

		h.enable(h.a)
		// A setting left out of the request keeps its value.
		r := h.want(h.call(h.a.owner, http.MethodPut, "/pager/v1/settings", `{"label_mode":"number"}`), http.StatusOK, "")
		if r.body["enabled"] != true || r.text("label_mode") != domain.LabelModeNumber {
			h.Fatalf("settings after a partial update = %v, want enabled in number mode", r.body)
		}
		h.want(h.call(h.a.owner, http.MethodPut, "/pager/v1/settings", `{"label_mode":"strict"}`), http.StatusBadRequest, "invalid_label_mode")
		if r := h.call(h.a.member, http.MethodGet, "/pager/v1/settings", ""); r.text("label_mode") != domain.LabelModeNumber {
			h.Fatalf("a refused mode took effect: %v", r.body)
		}
	})
}

// A rush of phones scanning at the same moment each get their own number, and
// two cashiers typing the same number on two phones leave it on one ticket.
func TestConcurrentScansAndLabelsKeepCodesAndNumbersUnique(t *testing.T) {
	eachBackend(t, func(h *harness) {
		h.enable(h.a)
		const phones = 60

		codes := make([]string, phones)
		statuses := make([]int, phones)
		start := make(chan struct{})
		var wg sync.WaitGroup
		for i := range phones {
			wg.Add(1)
			go func() {
				defer wg.Done()
				<-start
				r := h.scan(h.a)
				statuses[i], codes[i] = r.status, r.text("code")
			}()
		}
		close(start)
		wg.Wait()
		seen := map[string]bool{}
		for i, code := range codes {
			if statuses[i] != http.StatusOK || code == "" || seen[code] {
				h.Fatalf("scan %d = %d %q; codes %v", i, statuses[i], code, codes)
			}
			seen[code] = true
		}

		open := h.open(h.a)
		if len(open) != phones {
			h.Fatalf("%d tickets on the board for %d phones", len(open), phones)
		}
		for round := range 10 {
			first, second := open[2*round]["id"], open[2*round+1]["id"]
			number := fmt.Sprintf("R%d", round)
			results := make([]reply, 2)
			start := make(chan struct{})
			var wg sync.WaitGroup
			for i, id := range []any{first, second} {
				wg.Add(1)
				go func() {
					defer wg.Done()
					<-start
					results[i] = h.label(h.a.member, id, number)
				}()
			}
			close(start)
			wg.Wait()
			ok := 0
			for _, r := range results {
				switch {
				case r.status == http.StatusOK:
					ok++
				case r.code() != "label_taken":
					h.Fatalf("round %d: %d %v", round, r.status, r.body)
				}
			}
			if ok != 1 {
				h.Fatalf("round %d: %d tickets took number %s", round, ok, number)
			}
		}
	})
}

// The rules live in the database, not only in the service: a second open
// unlabelled ticket with a match number, or a second open ticket with an order
// number, is
// refused even when written directly.
func TestDatabaseRefusesDuplicateOpenCodesAndNumbers(t *testing.T) {
	db := testutil.OpenDB(t)
	repo := moduleinfra.NewRepository(db)
	ctx := context.Background()
	now := time.Now().UTC().Truncate(time.Millisecond)
	openSince, unlabelledSince := domain.OpenSince(now), domain.UnlabelledSince(now)
	businessID := now.UnixMicro()
	t.Cleanup(func() {
		_, _ = db.Exec("DELETE FROM pager_tickets WHERE business_id IN (?, ?)", businessID, businessID+1)
	})
	seq := 0
	scan := func(businessID int64, code string) (domain.Ticket, error) {
		seq++
		return repo.CreateTicket(ctx, domain.Ticket{BusinessID: businessID, Code: code, PublicToken: fmt.Sprintf("t%d-%d", businessID, seq), CreatedAt: now})
	}

	first, err := scan(businessID, "427")
	if err != nil {
		t.Fatalf("scan: %v", err)
	}
	if _, err := scan(businessID, "427"); !errors.Is(err, domain.ErrCodeTaken) {
		t.Fatalf("second open ticket with the match number: err = %v, want ErrCodeTaken", err)
	}
	if _, err := scan(businessID, "4270"); err != nil {
		t.Fatalf("a four digit fallback number: %v", err)
	}
	if _, err := scan(businessID, "4270"); !errors.Is(err, domain.ErrCodeTaken) {
		t.Fatalf("second open ticket with the four digit number: err = %v, want ErrCodeTaken", err)
	}
	if _, err := scan(businessID+1, "427"); err != nil {
		t.Fatalf("same match number at another business: %v", err)
	}
	// Labelling frees the match number.
	if err := repo.Label(ctx, businessID, first.ID, "42", domain.LabelNumber, time.Time{}, openSince, unlabelledSince); err != nil {
		t.Fatal(err)
	}
	second, err := scan(businessID, "427")
	if err != nil {
		t.Fatalf("match number of a labelled ticket: %v", err)
	}

	if err := repo.Label(ctx, businessID, second.ID, "42", domain.LabelNumber, time.Time{}, openSince, unlabelledSince); !errors.Is(err, domain.ErrLabelTaken) {
		t.Fatalf("second open ticket with the number: err = %v, want ErrLabelTaken", err)
	}
	if err := repo.Label(ctx, businessID, second.ID, "42", domain.LabelName, time.Time{}, openSince, unlabelledSince); err != nil {
		t.Fatalf("a name equal to an open number: %v", err)
	}
	// Ready is still open; collected frees the number.
	if err := repo.MarkReady(ctx, businessID, first.ID, now, openSince); err != nil {
		t.Fatal(err)
	}
	third, err := scan(businessID, "lion")
	if err != nil {
		t.Fatal(err)
	}
	if err := repo.Label(ctx, businessID, third.ID, "42", domain.LabelNumber, time.Time{}, openSince, unlabelledSince); !errors.Is(err, domain.ErrLabelTaken) {
		t.Fatalf("number of a ready ticket: err = %v, want ErrLabelTaken", err)
	}
	if err := repo.Collect(ctx, businessID, first.ID, openSince, unlabelledSince); err != nil {
		t.Fatal(err)
	}
	if err := repo.Label(ctx, businessID, third.ID, "42", domain.LabelNumber, time.Time{}, openSince, unlabelledSince); err != nil {
		t.Fatalf("number of a collected ticket: %v", err)
	}
}

func TestPublicRepliesNeverCarryTheTicketID(t *testing.T) {
	eachBackend(t, func(h *harness) {
		h.enable(h.a)

		keys := func(r reply) []string {
			out := make([]string, 0, len(r.body))
			for key := range r.body {
				out = append(out, key)
			}
			sort.Strings(out)
			return out
		}
		allowed := func(name string, r reply, fields ...string) {
			h.Helper()
			for _, key := range keys(r) {
				if !slices.Contains(fields, key) {
					h.Errorf("%s reply carries %q: %v", name, key, r.body)
				}
			}
		}

		scanned := h.want(h.scan(h.a), http.StatusOK, "")
		allowed("scan", scanned, "public_token", "code", "status")
		token := scanned.text("public_token")
		// 32 base64url characters carry 192 random bits.
		if len(token) != 32 {
			h.Fatalf("token %q is not 32 characters", token)
		}
		other := h.want(h.scan(h.a), http.StatusOK, "").text("public_token")
		if other == token {
			h.Fatal("two tickets share a token")
		}
		id := fmt.Sprint(h.open(h.a)[0]["id"])
		h.want(h.label(h.a.member, id, "42"), http.StatusOK, "")

		followed := h.want(h.publicTicket(token), http.StatusOK, "")
		allowed("ticket", followed, "label", "label_kind", "code", "status", "venue_name", "venue_logo_url", "ahead", "ready_at", "reminded_at", "acknowledged_at", "expected_ready_at", "review_url", "ringtone", "server_time", "source")
		if followed.text("venue_name") != "Cedar Café" || followed.text("server_time") != "2026-11-19T12:00:00.000Z" {
			h.Fatalf("ticket = %v", followed.body)
		}
		allowed("venue", h.call(nil, http.MethodGet, "/pager/v1/public/venues/"+h.a.slug, ""), "name", "logo_url", "enabled", "customer_numbers")

		// The id is not a way in, and neither is a token nobody was given.
		h.want(h.publicTicket(id), http.StatusNotFound, "ticket_not_found")
		h.want(h.publicTicket(strings.Repeat("A", 32)), http.StatusNotFound, "ticket_not_found")
	})
}

func TestStaffMovesATicketThroughItsStatuses(t *testing.T) {
	eachBackend(t, func(h *harness) {
		h.enable(h.a)
		token, id := h.labelled(h.a, "42")
		acknowledge := func() reply {
			return h.call(nil, http.MethodPost, "/pager/v1/public/tickets/"+token+"/acknowledge", "")
		}

		// Nothing to remind, undo or silence while the order is being made.
		h.want(h.move(h.a.member, id, "remind"), http.StatusConflict, "invalid_transition")
		h.want(h.move(h.a.member, id, "undo"), http.StatusConflict, "invalid_transition")
		h.want(acknowledge(), http.StatusOK, "")
		if early := h.publicTicket(token); early.text("acknowledged_at") != "" {
			h.Fatalf("a waiting ticket was acknowledged: %v", early.body)
		}

		h.clock.advance(time.Minute)
		ready := h.want(h.move(h.a.member, id, "ready"), http.StatusOK, "").ticket()
		if ready["status"] != domain.StatusReady || ready["ready_at"] != "2026-11-19T12:01:00.000Z" {
			h.Fatalf("ready = %v", ready)
		}
		h.want(h.move(h.a.member, id, "ready"), http.StatusConflict, "invalid_transition")

		// Silencing the bell is not collecting the order.
		h.clock.advance(time.Second)
		h.want(acknowledge(), http.StatusOK, "")
		silenced := h.want(h.publicTicket(token), http.StatusOK, "")
		if silenced.text("status") != domain.StatusReady || silenced.text("acknowledged_at") != "2026-11-19T12:01:01.000Z" {
			h.Fatalf("after acknowledge = %v", silenced.body)
		}

		// Calling again rings every phone again.
		h.clock.advance(time.Second)
		reminded := h.want(h.move(h.a.member, id, "remind"), http.StatusOK, "").ticket()
		if reminded["reminded_at"] != "2026-11-19T12:01:02.000Z" || reminded["acknowledged_at"] != nil {
			h.Fatalf("after remind = %v", reminded)
		}

		undone := h.want(h.move(h.a.member, id, "undo"), http.StatusOK, "").ticket()
		if undone["status"] != domain.StatusWaiting || undone["ready_at"] != nil || undone["reminded_at"] != nil {
			h.Fatalf("after undo = %v", undone)
		}

		collected := h.want(h.move(h.a.member, id, "collect"), http.StatusOK, "").ticket()
		if collected["status"] != domain.StatusCollected {
			h.Fatalf("after collect = %v", collected)
		}
		for _, action := range []string{"ready", "remind", "undo", "collect"} {
			h.want(h.move(h.a.member, id, action), http.StatusConflict, "invalid_transition")
		}
		if h.want(h.publicTicket(token), http.StatusOK, "").text("status") != domain.StatusCollected {
			h.Fatal("the phone was not told the order was collected")
		}

		// Collecting frees the number for the next order.
		_, next := h.scanned(h.a)
		h.want(h.label(h.a.member, next["id"], "42"), http.StatusOK, "")
		h.want(h.move(h.a.member, 999999999, "ready"), http.StatusNotFound, "ticket_not_found")
	})
}

func TestAheadCountsTheWaitingTicketsEnteredEarlier(t *testing.T) {
	eachBackend(t, func(h *harness) {
		h.enable(h.a)
		h.enable(h.b)
		// Another venue's queue is not this venue's queue, and a phone the
		// cashier has not labelled yet is not in the queue at all.
		h.labelled(h.b, "1")
		var tokens []string
		for i, number := range []string{"10", "11", "12"} {
			token, _ := h.labelled(h.a, number)
			tokens = append(tokens, token)
			if i == 0 {
				h.scanned(h.a)
			}
		}
		ahead := func(token string) any { return h.want(h.publicTicket(token), http.StatusOK, "").body["ahead"] }

		// A count of zero is left out of the reply.
		if ahead(tokens[0]) != nil || ahead(tokens[2]) != float64(2) {
			h.Fatalf("ahead = %v and %v, want none and 2", ahead(tokens[0]), ahead(tokens[2]))
		}
		h.want(h.move(h.a.member, h.open(h.a)[0]["id"], "ready"), http.StatusOK, "")
		if ahead(tokens[2]) != float64(1) || ahead(tokens[0]) != nil {
			h.Fatalf("after the first is ready: ahead = %v and %v, want 1 and none", ahead(tokens[2]), ahead(tokens[0]))
		}
	})
}

func TestOpenTicketsExpireAfterOneHour(t *testing.T) {
	eachBackend(t, func(h *harness) {
		h.enable(h.a)
		token, id := h.labelled(h.a, "42")

		h.clock.advance(domain.OpenLifetime)
		if h.want(h.publicTicket(token), http.StatusOK, "").text("status") != domain.StatusWaiting || len(h.open(h.a)) != 1 {
			h.Fatal("a ticket exactly one hour old is not open any more")
		}

		h.clock.advance(time.Millisecond)
		if got := h.want(h.publicTicket(token), http.StatusOK, "").text("status"); got != domain.StatusExpired {
			h.Fatalf("status past one hour = %q, want expired", got)
		}
		if open := h.open(h.a); len(open) != 0 {
			h.Fatalf("an expired ticket is still on the board: %v", open)
		}
		for _, action := range []string{"ready", "collect"} {
			h.want(h.move(h.a.member, id, action), http.StatusConflict, "invalid_transition")
		}

		// Tomorrow's order 42 is a new ticket; yesterday's phone stays expired.
		nextToken, _ := h.labelled(h.a, "42")
		if nextToken == token {
			h.Fatal("tomorrow's phone got yesterday's token")
		}
		if got := h.want(h.publicTicket(token), http.StatusOK, "").text("status"); got != domain.StatusExpired {
			h.Fatalf("the old ticket reads %q after its number was reused", got)
		}
		if open := h.open(h.a); len(open) != 1 || open[0]["id"] == id {
			h.Fatalf("board after the number was reused = %v", open)
		}
	})
}

func TestRateLimitsComeFromTheContract(t *testing.T) {
	h := newHarness(t, nil)
	h.enable(h.a)
	h.enable(h.b)
	const phone = "203.0.113.9:5000"
	venuePath := "/pager/v1/public/venues/" + h.a.slug

	for i := range 60 {
		if r := h.callFrom(phone, nil, http.MethodGet, venuePath, ""); r.status != http.StatusOK {
			t.Fatalf("request %d = %d, want 200", i+1, r.status)
		}
	}
	if r := h.callFrom(phone, nil, http.MethodGet, venuePath, ""); r.status != http.StatusTooManyRequests {
		t.Fatalf("61st request = %d, want 429 from @meta(rate_limit, 60/m)", r.status)
	}
	// The budget is per client and per venue, and staff routes carry none.
	if r := h.call(nil, http.MethodGet, venuePath, ""); r.status != http.StatusOK {
		t.Fatalf("another client = %d, want 200", r.status)
	}
	if r := h.callFrom(phone, nil, http.MethodGet, "/pager/v1/public/venues/"+h.b.slug, ""); r.status != http.StatusOK {
		t.Fatalf("same client at another venue = %d, want 200", r.status)
	}
	for range 130 {
		if r := h.callFrom(phone, h.a.member, http.MethodGet, "/pager/v1/tickets", ""); r.status != http.StatusOK {
			t.Fatalf("staff board poll = %d, want 200", r.status)
		}
	}
}

func TestCustomersTypeTheirReceiptNumberOnlyWhereTheVenueAllowsIt(t *testing.T) {
	eachBackend(t, func(h *harness) {
		h.enable(h.a)
		joinPath := "/pager/v1/public/venues/" + h.a.slug + "/join"
		join := func(number string) reply {
			return h.call(nil, http.MethodPost, joinPath, fmt.Sprintf(`{"number":%q}`, number))
		}

		h.want(join("42"), http.StatusConflict, "join_by_number_off")
		if venue := h.want(h.call(nil, http.MethodGet, "/pager/v1/public/venues/"+h.a.slug, ""), http.StatusOK, ""); venue.body["customer_numbers"] == true {
			h.Fatal("a scanning venue tells phones to type their number")
		}

		h.want(h.call(h.a.owner, http.MethodPut, "/pager/v1/settings", `{"customer_numbers":true}`), http.StatusOK, "")
		if venue := h.want(h.call(nil, http.MethodGet, "/pager/v1/public/venues/"+h.a.slug, ""), http.StatusOK, ""); venue.body["customer_numbers"] != true {
			h.Fatal("the venue does not tell phones to type their number")
		}

		// Nobody would label a scanned code here, so a scan is turned away.
		h.want(h.scan(h.a), http.StatusConflict, "type_your_number")

		joined := h.want(join(" ٤٢ "), http.StatusOK, "")
		if joined.text("label") != "42" || joined.text("status") != domain.StatusWaiting {
			h.Fatalf("join = %v, want a waiting ticket labelled 42", joined.body)
		}
		public := h.want(h.publicTicket(joined.text("public_token")), http.StatusOK, "")
		if public.text("label") != "42" || public.text("label_kind") != domain.LabelNumber {
			h.Fatalf("the phone reads %v", public.body)
		}
		if open := h.open(h.a); len(open) != 1 || open[0]["label"] != "42" {
			h.Fatalf("board = %v, want order 42 waiting with no cashier step", open)
		}

		// A second phone cannot follow, or silence, the same order.
		h.want(join("42"), http.StatusConflict, "label_taken")
		h.want(join("Sara"), http.StatusBadRequest, "invalid_label")
		// Nor can the cashier give a phone scanned before the switch the number.
		h.want(h.call(h.a.owner, http.MethodPut, "/pager/v1/settings", `{"customer_numbers":false}`), http.StatusOK, "")
		_, scanned := h.scanned(h.a)
		h.want(h.label(h.a.member, scanned["id"], "42"), http.StatusConflict, "label_taken")
	})
}

func TestTheVenueEstimateReachesThePhone(t *testing.T) {
	eachBackend(t, func(h *harness) {
		h.enable(h.a)
		h.want(h.call(h.a.owner, http.MethodPut, "/pager/v1/settings", `{"prep_minutes":5}`), http.StatusOK, "")

		token, _ := h.labelled(h.a, "42")
		want := h.clock.Now().Add(5 * time.Minute).UTC().Format("2006-01-02T15:04:05.000Z")
		if got := h.want(h.publicTicket(token), http.StatusOK, "").text("expected_ready_at"); got != want {
			h.Fatalf("expected_ready_at = %q, want the venue's 5 minutes, %q", got, want)
		}

		// The cashier can give one order its own time, or none.
		token, ticket := h.scanned(h.a)
		h.want(h.call(h.a.member, http.MethodPost, fmt.Sprintf("/pager/v1/tickets/%v/label", ticket["id"]), `{"label":"43","prep_minutes":12}`), http.StatusOK, "")
		want = h.clock.Now().Add(12 * time.Minute).UTC().Format("2006-01-02T15:04:05.000Z")
		if got := h.want(h.publicTicket(token), http.StatusOK, "").text("expected_ready_at"); got != want {
			h.Fatalf("expected_ready_at = %q, want 12 minutes, %q", got, want)
		}
		h.want(h.call(h.a.member, http.MethodPost, fmt.Sprintf("/pager/v1/tickets/%v/label", ticket["id"]), `{"label":"43","prep_minutes":0}`), http.StatusOK, "")
		if got := h.want(h.publicTicket(token), http.StatusOK, "").text("expected_ready_at"); got != "" {
			h.Fatalf("expected_ready_at = %q after the cashier cleared it", got)
		}
	})
}

func TestTheReviewLinkIsHTTPSAndReachesThePhone(t *testing.T) {
	eachBackend(t, func(h *harness) {
		h.enable(h.a)
		h.want(h.call(h.a.owner, http.MethodPut, "/pager/v1/settings", `{"review_url":"http://g.page/r/cedar"}`), http.StatusBadRequest, "invalid_review_url")
		h.want(h.call(h.a.owner, http.MethodPut, "/pager/v1/settings", `{"review_url":" https://g.page/r/cedar/review "}`), http.StatusOK, "")

		token, _ := h.labelled(h.a, "42")
		if got := h.want(h.publicTicket(token), http.StatusOK, "").text("review_url"); got != "https://g.page/r/cedar/review" {
			h.Fatalf("review_url = %q", got)
		}
		settings := h.want(h.call(h.a.member, http.MethodGet, "/pager/v1/settings", ""), http.StatusOK, "")
		if settings.text("review_url") != "https://g.page/r/cedar/review" {
			h.Fatalf("settings = %v", settings.body)
		}

		h.want(h.call(h.a.owner, http.MethodPut, "/pager/v1/settings", `{"review_url":""}`), http.StatusOK, "")
		if got := h.want(h.publicTicket(token), http.StatusOK, "").text("review_url"); got != "" {
			h.Fatalf("review_url = %q after the owner cleared it", got)
		}
	})
}

func TestTheVenueRingtoneReachesThePhone(t *testing.T) {
	eachBackend(t, func(h *harness) {
		h.enable(h.a)
		token, _ := h.labelled(h.a, "42")
		if got := h.want(h.publicTicket(token), http.StatusOK, "").text("ringtone"); got != domain.DefaultRingtone {
			h.Fatalf("ringtone = %q, want the bell by default", got)
		}

		h.want(h.call(h.a.owner, http.MethodPut, "/pager/v1/settings", `{"ringtone":"siren"}`), http.StatusBadRequest, "invalid_ringtone")
		h.want(h.call(h.a.owner, http.MethodPut, "/pager/v1/settings", `{"ringtone":"marimba"}`), http.StatusOK, "")
		if got := h.want(h.publicTicket(token), http.StatusOK, "").text("ringtone"); got != "marimba" {
			h.Fatalf("ringtone = %q, want marimba", got)
		}
	})
}

func TestStatsCountTheVenuesOrdersAndWaits(t *testing.T) {
	eachBackend(t, func(h *harness) {
		h.enable(h.a)
		h.enable(h.b)
		_, first := h.labelled(h.a, "41")
		h.labelled(h.a, "42")
		h.scanned(h.a) // a phone nobody labelled is not an order
		h.labelled(h.b, "7")
		h.clock.advance(4 * time.Minute)
		h.want(h.move(h.a.member, first, "ready"), http.StatusOK, "")

		stats := h.want(h.call(h.a.member, http.MethodGet, "/pager/v1/stats?days=7", ""), http.StatusOK, "")
		if stats.body["orders"] != float64(2) || stats.body["ready_orders"] != float64(1) {
			h.Fatalf("stats = %v, want 2 orders and 1 ready", stats.body)
		}
		if stats.body["avg_wait_seconds"] != float64(240) || stats.body["longest_wait_seconds"] != float64(240) {
			h.Fatalf("waits = %v, want 240 seconds", stats.body)
		}
		byHour, _ := stats.body["by_hour"].([]any)
		byDay, _ := stats.body["by_day"].([]any)
		if len(byHour) != 24 || byHour[12] != float64(2) || len(byDay) != 7 {
			h.Fatalf("by_hour = %v, by_day = %v", byHour, byDay)
		}
		h.want(h.call(nil, http.MethodGet, "/pager/v1/stats", ""), http.StatusForbidden, "forbidden")
	})
}

// Reads already treat a ticket past its lifetime as expired; the sweep closes
// it in storage too, at venues nobody has scanned at since.
func TestSweepClosesTicketsPastTheirLifetime(t *testing.T) {
	eachBackend(t, func(h *harness) {
		h.enable(h.a)
		unlabelled, _ := h.scanned(h.a)
		number, _ := h.labelled(h.a, "42")
		name, _ := h.labelled(h.a, "Sara")
		h.clock.advance(domain.UnlabelledLifetime + time.Second)
		recent, _ := h.labelled(h.a, "43")

		h.sweep()
		if got := h.storedStatus(unlabelled); got != domain.StatusExpired {
			h.Fatalf("unlabelled ticket past 15 minutes is stored as %q, want expired", got)
		}
		if got := h.storedStatus(number); got != domain.StatusWaiting {
			h.Fatalf("labelled ticket inside one hour is stored as %q, want waiting", got)
		}

		h.clock.advance(domain.OpenLifetime - domain.UnlabelledLifetime)
		h.sweep()
		for _, token := range []string{number, name} {
			if got := h.storedStatus(token); got != domain.StatusExpired {
				h.Fatalf("labelled ticket past one hour is stored as %q, want expired", got)
			}
		}
		if got := h.storedStatus(recent); got != domain.StatusWaiting {
			h.Fatalf("a ticket inside its lifetime is stored as %q, want waiting", got)
		}
	})
}

// One client looping the scan must not fill a venue's open unlabelled cap and
// lock real customers out, so it gets a budget across an unlabelled ticket's
// whole lifetime, not just the contract's per-minute one.
func TestOneClientCannotFillAVenueWithScans(t *testing.T) {
	h := newHarness(t, nil)
	h.enable(h.a)
	h.enable(h.b)
	const phone = "203.0.113.7:5000"
	scanPath := "/pager/v1/public/venues/" + h.a.slug + "/scan"

	for i := range domain.MaxScansPerClient {
		if r := h.callFrom(phone, nil, http.MethodPost, scanPath, "{}"); r.status != http.StatusOK {
			t.Fatalf("scan %d = %d, want 200", i+1, r.status)
		}
	}
	if r := h.callFrom(phone, nil, http.MethodPost, scanPath, "{}"); r.status != http.StatusTooManyRequests {
		t.Fatalf("scan %d from one client = %d, want 429", domain.MaxScansPerClient+1, r.status)
	}
	// Other customers, and the same phone at another venue, still get in.
	h.want(h.scan(h.a), http.StatusOK, "")
	if r := h.callFrom(phone, nil, http.MethodPost, "/pager/v1/public/venues/"+h.b.slug+"/scan", "{}"); r.status != http.StatusOK {
		t.Fatalf("same client at another venue = %d, want 200", r.status)
	}
	// Following a ticket is not a scan.
	token, _ := h.scanned(h.a)
	for range domain.MaxScansPerClient + 1 {
		if r := h.callFrom(phone, nil, http.MethodGet, "/pager/v1/public/tickets/"+token, ""); r.status != http.StatusOK {
			t.Fatalf("ticket poll = %d, want 200", r.status)
		}
	}
}

// The anonymous list is written by hand next to a generated route table, so
// it is checked against the mounted routes behind the real bearer gate.
func TestOnlyTheCustomerRoutesAreAnonymous(t *testing.T) {
	h := newHarness(t, nil)
	h.enable(h.a)
	token := h.want(h.scan(h.a), http.StatusOK, "").text("public_token")
	policy := serverhttp.NewRouteAccessPolicy()
	policy.RegisterAnonymousRoutes((&Module{}).GetAnonymousRoutes()...)
	gate := serverhttp.GetAuthMiddlewareFunc(policy, nil)(h.mux)

	for route, anonymous := range map[string]bool{
		"GET /pager/v1/public/venues/" + h.a.slug:                 true,
		"POST /pager/v1/public/venues/" + h.a.slug + "/scan":      true,
		"GET /pager/v1/public/tickets/" + token:                   true,
		"POST /pager/v1/public/tickets/" + token + "/acknowledge": true,
		"GET /pager/v1/public/push-key":                           true,
		"POST /pager/v1/public/tickets/" + token + "/push":        true,
		"GET /pager/v1/tickets":                                   false,
		"POST /pager/v1/tickets/7/label":                          false,
		"POST /pager/v1/tickets/7/ready":                          false,
		"POST /pager/v1/tickets/7/remind":                         false,
		"POST /pager/v1/tickets/7/undo":                           false,
		"POST /pager/v1/tickets/7/collect":                        false,
		"GET /pager/v1/settings":                                  false,
		"PUT /pager/v1/settings":                                  false,
	} {
		method, target, _ := strings.Cut(route, " ")
		req := httptest.NewRequest(method, target, strings.NewReader(`{"label":"42",`+validSubscriptionFields+`}`))
		req.Header.Set("Content-Type", "application/json")
		if _, pattern := h.mux.Handler(req); pattern == "" {
			t.Errorf("%s is not a mounted route", route)
		}
		rec := httptest.NewRecorder()
		gate.ServeHTTP(rec, req)
		if anonymous && rec.Code != http.StatusOK {
			t.Errorf("%s without a session = %d %s, want 200", route, rec.Code, rec.Body.String())
		}
		if !anonymous && rec.Code != http.StatusUnauthorized {
			t.Errorf("%s without a session = %d %s, want 401", route, rec.Code, rec.Body.String())
		}
	}
}

// The venue is the business the public menu resolves for the same slug, read
// through the business module rather than a copy of its query.
func TestVenueIsTheBusinessBehindTheMenuSlug(t *testing.T) {
	db := testutil.OpenDB(t)
	ctx := context.Background()
	businessID := time.Now().UnixMicro()
	slug := fmt.Sprintf("pager-test-%d", businessID)
	logo := "https://cdn.example.test/" + slug + ".png"
	if _, err := db.Exec("INSERT INTO businesses (id, name, owner_id, slug, logo_url) VALUES (?, ?, ?, ?, ?)", businessID, "Pager Test "+slug, businessID, slug, logo); err != nil {
		t.Fatalf("seed business: %v", err)
	}
	t.Cleanup(func() {
		for _, statement := range []string{
			"DELETE FROM pager_tickets WHERE business_id = ?",
			"DELETE FROM pager_settings WHERE business_id = ?",
			"DELETE FROM businesses WHERE id = ?",
		} {
			if _, err := db.Exec(statement, businessID); err != nil {
				t.Errorf("clean up: %v", err)
			}
		}
	})

	module := NewModule(ctx, db, business.NewModule(ctx, db))
	h := &harness{T: t, mux: http.NewServeMux()}
	module.RegisterAPI(h.mux)
	enabled := true
	if _, err := module.service.UpdateSettings(ctx, businessID, application.SettingsPatch{Enabled: &enabled}); err != nil {
		t.Fatalf("enable: %v", err)
	}

	// The menu lower-cases and trims the slug; so does the pager.
	found := h.want(h.call(nil, http.MethodGet, "/pager/v1/public/venues/"+strings.ToUpper(slug), ""), http.StatusOK, "")
	if found.text("name") != "Pager Test "+slug {
		t.Fatalf("venue = %v", found.body)
	}
	token := h.want(h.call(nil, http.MethodPost, "/pager/v1/public/venues/"+slug+"/scan", ""), http.StatusOK, "").text("public_token")
	followed := h.want(h.publicTicket(token), http.StatusOK, "")
	if got := followed.text("venue_name"); got != "Pager Test "+slug {
		t.Fatalf("venue_name = %q", got)
	}
	// The ticket page shows the venue's logo; the phone never sees the venue reply.
	if got := followed.text("venue_logo_url"); got != logo {
		t.Fatalf("venue_logo_url = %q, want %q", got, logo)
	}

	// A deactivated business has no pager, whatever its settings say.
	if _, err := db.Exec("UPDATE businesses SET is_active = FALSE WHERE id = ?", businessID); err != nil {
		t.Fatal(err)
	}
	h.want(h.call(nil, http.MethodGet, "/pager/v1/public/venues/"+slug, ""), http.StatusNotFound, "venue_not_found")
	h.want(h.publicTicket(token), http.StatusNotFound, "ticket_not_found")
}

func TestOnEnabledFiresOnlyWhenPagerTurnsOn(t *testing.T) {
	h := newHarness(t, nil)
	var captured []int64
	h.service.SetOnEnabled(func(_ context.Context, businessID int64) {
		captured = append(captured, businessID)
	})

	h.enable(h.a)
	if len(captured) != 1 || captured[0] != h.a.businessID {
		t.Fatalf("captured after first enable = %v, want [%d]", captured, h.a.businessID)
	}
	// Updating label_mode while already enabled does not re-trigger lead capture.
	h.want(h.call(h.a.owner, http.MethodPut, "/pager/v1/settings", `{"label_mode":"number"}`), http.StatusOK, "")
	if len(captured) != 1 {
		t.Fatalf("captured after label_mode update = %v, want 1", captured)
	}
	// Turning off does not trigger.
	h.want(h.call(h.a.owner, http.MethodPut, "/pager/v1/settings", `{"enabled":false}`), http.StatusOK, "")
	if len(captured) != 1 {
		t.Fatalf("captured after disable = %v, want 1", captured)
	}
}

func TestStaffSeeWhetherThePhoneIsFollowing(t *testing.T) {
	eachBackend(t, func(h *harness) {
		h.enablePush()
		h.enable(h.a)
		token, id := h.labelled(h.a, "42")
		ticketOf := func() map[string]any {
			for _, ticket := range h.open(h.a) {
				if fmt.Sprint(ticket["id"]) == fmt.Sprint(id) {
					return ticket
				}
			}
			h.Fatalf("ticket %v not on the board", id)
			return nil
		}

		if ticket := ticketOf(); ticket["phone_seen_at"] != nil || ticket["push_on"] == true {
			h.Fatalf("a ticket no page has opened = %v, want no phone yet", ticket)
		}

		h.want(h.publicTicket(token), http.StatusOK, "")
		first := ticketOf()["phone_seen_at"]
		if first != "2026-11-19T12:00:00.000Z" {
			h.Fatalf("phone_seen_at after a poll = %v", first)
		}
		// Polls closer together than PhoneSeenEvery keep the first time.
		h.clock.advance(domain.PhoneSeenEvery - time.Second)
		h.want(h.publicTicket(token), http.StatusOK, "")
		if got := ticketOf()["phone_seen_at"]; got != first {
			h.Fatalf("phone_seen_at moved within %v: %v", domain.PhoneSeenEvery, got)
		}
		h.clock.advance(time.Second)
		h.want(h.publicTicket(token), http.StatusOK, "")
		if got := ticketOf()["phone_seen_at"]; got != "2026-11-19T12:00:20.000Z" {
			h.Fatalf("phone_seen_at after %v = %v", domain.PhoneSeenEvery, got)
		}

		h.want(h.subscribe(token, endpoint("a"), testP256dh, testAuth), http.StatusOK, "")
		if ticketOf()["push_on"] != true {
			h.Fatalf("push_on after a subscription = %v", ticketOf()["push_on"])
		}

		// A ticket nobody follows stays unfollowed, whatever other venues' browsers do.
		_, quietID := h.labelled(h.a, "43")
		h.enable(h.b)
		other, _ := h.labelled(h.b, "43")
		h.want(h.subscribe(other, endpoint("b"), testP256dh, testAuth), http.StatusOK, "")
		for _, ticket := range h.open(h.a) {
			if fmt.Sprint(ticket["id"]) == fmt.Sprint(quietID) && (ticket["push_on"] == true || ticket["phone_seen_at"] != nil) {
				h.Fatalf("an unfollowed ticket reads as followed: %v", ticket)
			}
		}
	})
}
