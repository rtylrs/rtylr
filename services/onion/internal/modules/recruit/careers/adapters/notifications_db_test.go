package careersadapters_test

import (
	"bytes"
	"context"
	"encoding/json"
	"fmt"
	"net/http"
	"net/http/httptest"
	"strings"
	"testing"
	"time"

	"github.com/voxire/onion/internal/modules/notifications"
	"github.com/voxire/onion/internal/modules/organization/scopes"
	"github.com/voxire/onion/internal/modules/recruit/careers"
	careersadapters "github.com/voxire/onion/internal/modules/recruit/careers/adapters"
	authPkg "github.com/voxire/onion/internal/platform/auth"
	"github.com/voxire/onion/internal/platform/authorization"
	serverHttp "github.com/voxire/onion/internal/platform/server/http"
	"github.com/voxire/onion/internal/testutil"
)

func TestPublicApplicationNotifiesPermittedRecruitersAndIsolatesBusinesses(t *testing.T) {
	db := testutil.OpenDB(t)
	ctx := context.Background()

	seed := time.Now().UnixMicro()
	slugA := fmt.Sprintf("cafe-a-%d", seed)
	slugB := fmt.Sprintf("cafe-b-%d", seed)

	createUser := func(tag string) int64 {
		res, err := db.ExecContext(ctx,
			`INSERT INTO users (email, password_hash, full_name, onboarded) VALUES (?, 'fixture', ?, 1)`,
			fmt.Sprintf("t924-%s-%d@example.test", tag, seed), tag+" Tester",
		)
		if err != nil {
			t.Fatalf("insert user %s: %v", tag, err)
		}
		id, err := res.LastInsertId()
		if err != nil {
			t.Fatalf("user id %s: %v", tag, err)
		}
		return id
	}

	ownerA := createUser("ownerA")
	recruiterA := createUser("recruiterA")
	noPermA := createUser("noPermA")
	optedOutA := createUser("optedOutA")
	emailOnlyA := createUser("emailOnlyA")
	ownerB := createUser("ownerB")
	recruiterB := createUser("recruiterB")
	allUsers := []int64{ownerA, recruiterA, noPermA, optedOutA, emailOnlyA, ownerB, recruiterB}

	createBusiness := func(name string, ownerID int64) int64 {
		res, err := db.ExecContext(ctx, `INSERT INTO businesses (name, owner_id, is_active) VALUES (?, ?, TRUE)`, name, ownerID)
		if err != nil {
			t.Fatalf("insert business %s: %v", name, err)
		}
		id, err := res.LastInsertId()
		if err != nil {
			t.Fatalf("business id %s: %v", name, err)
		}
		return id
	}

	bizA := createBusiness(fmt.Sprintf("RecruitNotifyA-%d", seed), ownerA)
	bizB := createBusiness(fmt.Sprintf("RecruitNotifyB-%d", seed), ownerB)

	addMember := func(bizID, userID int64) {
		if _, err := db.ExecContext(ctx,
			`INSERT INTO authorization_business_members (business_id, user_id, status) VALUES (?, ?, 'active')`,
			bizID, userID,
		); err != nil {
			t.Fatalf("insert authorization_business_members (%d,%d): %v", bizID, userID, err)
		}
	}
	addMember(bizA, ownerA)
	addMember(bizA, recruiterA)
	addMember(bizA, noPermA)
	addMember(bizA, optedOutA)
	addMember(bizA, emailOnlyA)
	addMember(bizB, ownerB)
	addMember(bizB, recruiterB)

	// Seed customization + published opening for Business A and Business B.
	if _, err := db.ExecContext(ctx,
		`INSERT INTO careers_customizations (owner_id, business_id, slug, brand_name, email_notifications) VALUES (?, ?, ?, 'Cafe A', 0), (?, ?, ?, 'Cafe B', 0)`,
		ownerA, bizA, slugA, ownerB, bizB, slugB,
	); err != nil {
		t.Fatalf("insert careers_customizations: %v", err)
	}
	resCareer, err := db.ExecContext(ctx,
		`INSERT INTO careers (business_id, owner_id, title, slug, details, is_active, is_published) VALUES (?, ?, 'Barista', 'barista', 'Pull great espresso', 1, 1)`,
		bizA, ownerA,
	)
	if err != nil {
		t.Fatalf("insert career: %v", err)
	}
	careerID, err := resCareer.LastInsertId()
	if err != nil {
		t.Fatalf("career id: %v", err)
	}

	// Preferences:
	// - optedOutA disables both in_app and email for recruit.application.received.
	// - emailOnlyA disables in_app but keeps email enabled.
	if _, err := db.ExecContext(ctx,
		`INSERT INTO hub_notification_preferences (business_id, user_id, event_type, channel, enabled) VALUES
		 (?, ?, 'recruit.application.received', 'in_app', 0),
		 (?, ?, 'recruit.application.received', 'email', 0),
		 (?, ?, 'recruit.application.received', 'in_app', 0),
		 (?, ?, 'recruit.application.received', 'email', 1)`,
		bizA, optedOutA, bizA, optedOutA, bizA, emailOnlyA, bizA, emailOnlyA,
	); err != nil {
		t.Fatalf("insert notification preferences: %v", err)
	}

	t.Cleanup(func() {
		bg := context.Background()
		for _, stmt := range []string{
			"DELETE FROM hub_notifications WHERE business_id IN (?, ?)",
			"DELETE FROM hub_notification_preferences WHERE business_id IN (?, ?)",
			"DELETE FROM careers_submissions WHERE business_id IN (?, ?)",
			"DELETE FROM careers WHERE business_id IN (?, ?)",
			"DELETE FROM careers_customizations WHERE business_id IN (?, ?)",
			"DELETE FROM authorization_business_members WHERE business_id IN (?, ?)",
			"DELETE FROM businesses WHERE id IN (?, ?)",
		} {
			_, _ = db.ExecContext(bg, stmt, bizA, bizB)
		}
		for _, uid := range allUsers {
			_, _ = db.ExecContext(bg, "DELETE FROM users WHERE id = ?", uid)
		}
	})

	// Access map mirroring real EffectiveAccess resolution by permission (never role name).
	accessFor := func(_ context.Context, businessID, userID int64) (*authorization.EffectiveAccess, error) {
		switch {
		case businessID == bizA && userID == ownerA:
			return &authorization.EffectiveAccess{
				BusinessID: bizA, IsOwner: true,
				Apps: []authorization.EffectiveAppAccess{{AppID: authorization.AppRecruit, Licensed: true, HasAccess: true, Permissions: []string{"recruit:candidates:view"}}},
			}, nil
		case businessID == bizA && (userID == recruiterA || userID == optedOutA || userID == emailOnlyA):
			return &authorization.EffectiveAccess{
				BusinessID: bizA,
				Apps: []authorization.EffectiveAppAccess{{AppID: authorization.AppRecruit, Licensed: true, HasAccess: true, Permissions: []string{"recruit:candidates:view"}}},
			}, nil
		case businessID == bizA && userID == noPermA:
			// Has Recruit app access (e.g. jobs only) but NOT recruit:candidates:view.
			return &authorization.EffectiveAccess{
				BusinessID: bizA,
				Apps: []authorization.EffectiveAppAccess{{AppID: authorization.AppRecruit, Licensed: true, HasAccess: true, Permissions: []string{"recruit:jobs:view"}}},
			}, nil
		case businessID == bizB && (userID == ownerB || userID == recruiterB):
			return &authorization.EffectiveAccess{
				BusinessID: bizB, IsOwner: userID == ownerB,
				Apps: []authorization.EffectiveAppAccess{{AppID: authorization.AppRecruit, Licensed: true, HasAccess: true, Permissions: []string{"recruit:candidates:view"}}},
			}, nil
		default:
			return nil, nil
		}
	}

	scopeReader := scopes.NewReader(db)
	notifMod := notifications.NewModule(ctx, db).
		WithMembers(scopeReader).
		WithPeople(func(pCtx context.Context, bID int64) ([]notifications.Person, error) {
			users, err := scopeReader.ActiveBusinessUsers(pCtx, bID)
			if err != nil {
				return nil, err
			}
			people := make([]notifications.Person, 0, len(users))
			for _, u := range users {
				people = append(people, notifications.Person{ID: u.ID, Name: u.Name})
			}
			return people, nil
		}).
		WithAccess(accessFor)

	careersMod := careers.NewModule(ctx, db).
		WithApplicationNotifier(careersadapters.NewApplicationNotifier(notifMod))

	router := serverHttp.NewLegacyRoutes()
	careersMod.RegisterRoutes(ctx, router)

	// Submit a public application to Business A's "Barista" role with sensitive CV & contact info.
	applyBody, _ := json.Marshal(map[string]any{
		"slug":           slugA,
		"career_slug":    "barista",
		"candidate_name": "Maya Haddad",
		"email":          "maya.private@example.test",
		"phone":          "+96170999888",
		"resume_url":     "https://cdn.example.test/files/secret-cv-uuid.pdf",
		"cover_letter":   "Confidential cover letter details",
	})
	req := httptest.NewRequest(http.MethodPost, "/recruit/public/apply", bytes.NewReader(applyBody))
	req.Header.Set("Content-Type", "application/json")
	rec := httptest.NewRecorder()
	router.ServeHTTP(rec, req)
	if rec.Code != http.StatusOK {
		t.Fatalf("POST /recruit/public/apply status = %d, body = %s", rec.Code, rec.Body.String())
	}

	var submissionID int64
	if err := db.QueryRowContext(ctx,
		`SELECT id FROM careers_submissions WHERE business_id = ? AND career_id = ? ORDER BY id DESC LIMIT 1`,
		bizA, careerID,
	).Scan(&submissionID); err != nil {
		t.Fatalf("lookup created submission: %v", err)
	}

	type notifRow struct {
		businessID   int64
		userID       int64
		app          string
		eventType    string
		title        string
		body         string
		subjectType  string
		subjectID    int64
		subjectTitle string
		link         string
		needsAction  bool
		showInApp    bool
		emailWanted  bool
		doneAtValid  bool
	}
	loadNotifs := func() map[int64]notifRow {
		rows, err := db.QueryContext(ctx,
			`SELECT business_id, user_id, app, event_type, title, body, subject_type, subject_id, subject_title, link, needs_action, show_in_app, email_wanted, resolved_at IS NOT NULL
			 FROM hub_notifications WHERE business_id IN (?, ?)`,
			bizA, bizB,
		)
		if err != nil {
			t.Fatalf("query hub_notifications: %v", err)
		}
		defer rows.Close()
		out := make(map[int64]notifRow)
		for rows.Next() {
			var r notifRow
			if err := rows.Scan(&r.businessID, &r.userID, &r.app, &r.eventType, &r.title, &r.body, &r.subjectType, &r.subjectID, &r.subjectTitle, &r.link, &r.needsAction, &r.showInApp, &r.emailWanted, &r.doneAtValid); err != nil {
				t.Fatalf("scan hub_notifications: %v", err)
			}
			out[r.userID] = r
		}
		return out
	}

	got := loadNotifs()

	// Owner A and Recruiter A both receive in-app + email notifications with opening, candidate, and link.
	wantLink := fmt.Sprintf("/recruit/submissions?submission=%d", submissionID)
	for _, uid := range []int64{ownerA, recruiterA} {
		n, ok := got[uid]
		if !ok {
			t.Fatalf("expected notification for user %d, got none", uid)
		}
		if n.businessID != bizA || n.app != "recruit" || n.eventType != "recruit.application.received" {
			t.Fatalf("user %d notification scope/type = %+v", uid, n)
		}
		if n.subjectTitle != "Barista" || n.body != "Maya Haddad" || n.link != wantLink || !n.needsAction || !n.showInApp || !n.emailWanted {
			t.Fatalf("user %d notification payload = %+v", uid, n)
		}
		combined := strings.ToLower(n.title + " " + n.body + " " + n.subjectTitle + " " + n.link)
		for _, forbidden := range []string{"maya.private@example.test", "+96170999888", "secret-cv-uuid", "confidential cover letter"} {
			if strings.Contains(combined, forbidden) {
				t.Fatalf("notification leaked sensitive data %q in %q", forbidden, combined)
			}
		}
	}

	// Member without recruit:candidates:view is NOT notified.
	if _, ok := got[noPermA]; ok {
		t.Fatalf("user without recruit:candidates:view was notified: %+v", got[noPermA])
	}

	// Member who turned off both in_app and email is NOT notified.
	if _, ok := got[optedOutA]; ok {
		t.Fatalf("opted-out user received notification row: %+v", got[optedOutA])
	}

	// Member who turned off in_app but kept email gets a hidden row (show_in_app=false, email_wanted=true).
	emailOnly, ok := got[emailOnlyA]
	if !ok || emailOnly.showInApp || !emailOnly.emailWanted {
		t.Fatalf("email-only user row = %+v (exists=%v), want show_in_app=false email_wanted=true", emailOnly, ok)
	}

	// Two businesses: nobody in Business B is notified.
	for _, uid := range []int64{ownerB, recruiterB} {
		if _, ok := got[uid]; ok {
			t.Fatalf("business B user %d received business A notification: %+v", uid, got[uid])
		}
	}

	// Updating submission status out of "new" resolves pending needs_action notifications.
	statusBody, _ := json.Marshal(map[string]any{"id": submissionID, "status": "reviewed"})
	statusReq := httptest.NewRequest(http.MethodPut, "/recruit/submissions/status", bytes.NewReader(statusBody))
	statusReq.Header.Set("Content-Type", "application/json")
	statusUser := &authPkg.AuthUser{
		UserID:     recruiterA,
		BusinessID: bizA,
		EffectiveAccess: &authorization.EffectiveAccess{
			BusinessID: bizA,
			Apps: []authorization.EffectiveAppAccess{{
				AppID: authorization.AppRecruit, Licensed: true, HasAccess: true,
				Permissions: []string{"recruit:candidates:view", "recruit:candidates:edit"},
			}},
		},
	}
	statusReq = statusReq.WithContext(authPkg.WithAuthUser(statusReq.Context(), statusUser))
	statusRec := httptest.NewRecorder()
	router.ServeHTTP(statusRec, statusReq)
	if statusRec.Code != http.StatusOK {
		t.Fatalf("PUT /recruit/submissions/status status = %d, body = %s", statusRec.Code, statusRec.Body.String())
	}

	afterResolve := loadNotifs()
	for _, uid := range []int64{ownerA, recruiterA} {
		if !afterResolve[uid].doneAtValid {
			t.Fatalf("expected notification for user %d to be resolved after status update", uid)
		}
	}
}
