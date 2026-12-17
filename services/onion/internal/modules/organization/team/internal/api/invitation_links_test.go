package api

import (
	"context"
	"database/sql"
	"errors"
	"fmt"
	"net/http"
	"reflect"
	"testing"
	"time"

	"github.com/voxire/onion/internal/modules/organization/team/internal/application"
	moduleinfra "github.com/voxire/onion/internal/modules/organization/team/internal/infrastructure"
	"github.com/voxire/onion/internal/platform/onekiterrors"
	"github.com/voxire/onion/internal/testutil"
	hubteaminvitationsv1 "github.com/voxire/voxie/gen/go/hub/team/invitations/v1"
)

// invitationLink is an invitation of a made-up person to businessID.
type invitationLink struct {
	token, email string
	userID       int64
}

func seedInvitationLink(t *testing.T, db *sql.DB, businessID int64, memberStatus string, expiresAt time.Time) invitationLink {
	t.Helper()
	ctx := context.Background()
	suffix := time.Now().UnixNano()
	link := invitationLink{
		token: fmt.Sprintf("invitation-link-%d", suffix),
		email: fmt.Sprintf("invitation-link-%d@test.local", suffix),
	}
	result, err := db.ExecContext(ctx,
		`INSERT INTO users (email, username, password_hash, full_name) VALUES (?, ?, '', 'Basma Example')`,
		link.email, fmt.Sprintf("invitation-link-%d", suffix))
	if err != nil {
		t.Fatalf("insert invited person: %v", err)
	}
	if link.userID, err = result.LastInsertId(); err != nil {
		t.Fatalf("invited person id: %v", err)
	}
	t.Cleanup(func() {
		for _, query := range []string{
			"DELETE FROM user_provisioning_states WHERE user_id = ?",
			"DELETE FROM authorization_business_members WHERE user_id = ?",
			"DELETE FROM invite_tokens WHERE user_id = ?",
			"DELETE FROM users WHERE id = ?",
		} {
			_, _ = db.ExecContext(ctx, query, link.userID)
		}
	})
	if _, err := db.ExecContext(ctx,
		`INSERT INTO authorization_business_members (business_id, user_id, member_type, status) VALUES (?, ?, 'member', ?)`,
		businessID, link.userID, memberStatus); err != nil {
		t.Fatalf("insert membership: %v", err)
	}
	if _, err := db.ExecContext(ctx,
		`INSERT INTO invite_tokens (user_id, business_id, token, expires_at) VALUES (?, ?, ?, ?)`,
		link.userID, businessID, link.token, expiresAt); err != nil {
		t.Fatalf("insert invitation: %v", err)
	}
	return link
}

func businessName(t *testing.T, db *sql.DB, businessID int64) string {
	t.Helper()
	var name string
	if err := db.QueryRowContext(context.Background(), "SELECT name FROM businesses WHERE id = ?", businessID).Scan(&name); err != nil {
		t.Fatalf("read business name: %v", err)
	}
	return name
}

// What somebody who holds only a link is told about the invitation.
func TestVerifyInviteTellsEachLinkOnlyWhatItMay(t *testing.T) {
	db := testutil.OpenDB(t)
	ctx := context.Background()
	api := NewInvitationsAPI(application.NewService(ctx, moduleinfra.NewRepository(db)))
	_, businessID := seedBulkInviteTenant(t, db)
	_, otherBusinessID := seedBulkInviteTenant(t, db)
	nextHour := time.Now().Add(time.Hour)

	open := seedInvitationLink(t, db, businessID, "pending", nextHour)
	openElsewhere := seedInvitationLink(t, db, otherBusinessID, "pending", nextHour)
	used := seedInvitationLink(t, db, businessID, "pending", nextHour)
	if _, err := api.AcceptInvite(ctx, &hubteaminvitationsv1.AcceptInviteRequest{Token: used.token, Password: "Made-up-Pass-1"}); err != nil {
		t.Fatalf("AcceptInvite: %v", err)
	}
	expired := seedInvitationLink(t, db, businessID, "pending", time.Now().Add(-time.Hour))
	withdrawn := seedInvitationLink(t, db, businessID, "revoked", nextHour)

	for name, test := range map[string]struct {
		token string
		want  *hubteaminvitationsv1.VerifyInviteResponse
	}{
		"open": {open.token, &hubteaminvitationsv1.VerifyInviteResponse{
			Valid: true, Email: open.email, FullName: "Basma Example", BusinessName: businessName(t, db, businessID),
		}},
		"open, from another business": {openElsewhere.token, &hubteaminvitationsv1.VerifyInviteResponse{
			Valid: true, Email: openElsewhere.email, FullName: "Basma Example", BusinessName: businessName(t, db, otherBusinessID),
		}},
		"used":      {used.token, &hubteaminvitationsv1.VerifyInviteResponse{Accepted: true}},
		"expired":   {expired.token, &hubteaminvitationsv1.VerifyInviteResponse{}},
		"withdrawn": {withdrawn.token, &hubteaminvitationsv1.VerifyInviteResponse{}},
		"unknown":   {"made-up-code", &hubteaminvitationsv1.VerifyInviteResponse{}},
	} {
		t.Run(name, func(t *testing.T) {
			got, err := api.VerifyInvite(ctx, &hubteaminvitationsv1.VerifyInviteRequest{Token: test.token})
			if err != nil {
				t.Fatalf("VerifyInvite: %v", err)
			}
			if !reflect.DeepEqual(got, test.want) {
				t.Fatalf("VerifyInvite = %+v, want %+v", got, test.want)
			}
		})
	}
}

// A withdrawn invitation is refused, and the account stays as it was.
func TestAcceptInviteRefusesAWithdrawnInvitation(t *testing.T) {
	db := testutil.OpenDB(t)
	ctx := context.Background()
	api := NewInvitationsAPI(application.NewService(ctx, moduleinfra.NewRepository(db)))
	_, businessID := seedBulkInviteTenant(t, db)
	withdrawn := seedInvitationLink(t, db, businessID, "revoked", time.Now().Add(time.Hour))

	_, err := api.AcceptInvite(ctx, &hubteaminvitationsv1.AcceptInviteRequest{Token: withdrawn.token, Password: "Made-up-Pass-1"})
	var refused *onekiterrors.Error
	if !errors.As(err, &refused) || refused.HTTPStatusCode() != http.StatusBadRequest || refused.GetMessage() != "Invalid or expired invitation" {
		t.Fatalf("AcceptInvite error = %v, want a 400 that the invitation is not valid", err)
	}
	var passwordHash string
	if err := db.QueryRowContext(ctx, "SELECT password_hash FROM users WHERE id = ?", withdrawn.userID).Scan(&passwordHash); err != nil {
		t.Fatalf("read account: %v", err)
	}
	if passwordHash != "" {
		t.Fatal("a refused invitation set a password")
	}
}

// When HR ends somebody's employment, their open invitation ends too, and does
// not open again with a later invitation.
func TestTerminationEndsAnOpenInvitation(t *testing.T) {
	db := testutil.OpenDB(t)
	ctx := context.Background()
	service := application.NewService(ctx, moduleinfra.NewRepository(db))
	api := NewInvitationsAPI(service)
	_, businessID := seedBulkInviteTenant(t, db)
	_, otherBusinessID := seedBulkInviteTenant(t, db)
	link := seedInvitationLink(t, db, businessID, "pending", time.Now().Add(time.Hour))
	elsewhere := seedInvitationLink(t, db, otherBusinessID, "pending", time.Now().Add(time.Hour))

	for _, userID := range []int64{link.userID, elsewhere.userID} {
		if err := service.RevokeAccessForTerminated(ctx, businessID, userID); err != nil {
			t.Fatalf("RevokeAccessForTerminated: %v", err)
		}
	}
	if _, err := db.ExecContext(ctx,
		"UPDATE authorization_business_members SET status = 'pending' WHERE business_id = ? AND user_id = ?",
		businessID, link.userID); err != nil {
		t.Fatalf("invite again: %v", err)
	}

	for token, want := range map[string]bool{link.token: false, elsewhere.token: true} {
		got, err := api.VerifyInvite(ctx, &hubteaminvitationsv1.VerifyInviteRequest{Token: token})
		if err != nil || got.Valid != want {
			t.Errorf("VerifyInvite(%s) = %+v, %v, want valid %t", token, got, err, want)
		}
	}
}

// An invitation that could not be read is not the same as one that is not valid.
func TestVerifyInviteReportsThatItCouldNotCheck(t *testing.T) {
	db := testutil.OpenDB(t)
	api := NewInvitationsAPI(application.NewService(context.Background(), moduleinfra.NewRepository(db)))
	stopped, cancel := context.WithCancel(context.Background())
	cancel()

	_, err := api.VerifyInvite(stopped, &hubteaminvitationsv1.VerifyInviteRequest{Token: "made-up-code"})
	var failure *onekiterrors.Error
	if !errors.As(err, &failure) || failure.HTTPStatusCode() != http.StatusInternalServerError {
		t.Fatalf("VerifyInvite error = %v, want a 500", err)
	}
}
