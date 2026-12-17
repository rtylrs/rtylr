package application

import (
	"context"
	"errors"
	"fmt"
	"strings"
	"time"

	"github.com/voxire/onion/internal/modules/organization/team/internal/domain"
	"github.com/voxire/onion/internal/platform/authorization"
	"github.com/voxire/onion/internal/platform/config"
	"github.com/voxire/onion/internal/platform/logger"
	"github.com/voxire/onion/internal/platform/utils/passwordutils"
)

// VerifyInviteToken says who an open invitation is for and which business it
// comes from. For a link that cannot be accepted it says only why:
// ErrTokenAlreadyUsed, ErrTokenExpired or ErrInviteNotFound.
func (s *Service) VerifyInviteToken(ctx context.Context, token string) (domain.InviteDetails, error) {
	invite, businessName, err := s.openInvite(ctx, token)
	if err != nil {
		return domain.InviteDetails{}, err
	}
	email, fullName, _, err := s.repo.GetUserByID(ctx, invite.UserID)
	if errors.Is(err, domain.ErrUserNotFound) {
		return domain.InviteDetails{}, domain.ErrInviteNotFound
	}
	if err != nil {
		return domain.InviteDetails{}, err
	}
	return domain.InviteDetails{Email: email, FullName: fullName, BusinessName: businessName}, nil
}

// openInvite returns an invitation that can be accepted now, with the name of
// its business, which must still exist and still offer the membership.
//
// The invite row is the authoritative binding: InviteUser records the business
// it granted access in, so that is what the accept activates. It does not
// depend on who owns the business now, so an invitation survives an ownership
// transfer. users.business_id is deliberately not consulted. It is the member's
// *own* default business, not the invitation's, so it names a different tenant
// whenever somebody who already belongs to one is invited to another.
//
// The invitation itself grants pending membership. Requiring an active
// membership before accepting would make new invitations impossible to accept.
func (s *Service) openInvite(ctx context.Context, token string) (domain.InviteToken, string, error) {
	invite, tokenErr := s.repo.GetInviteToken(ctx, token)
	if tokenErr != nil && !errors.Is(tokenErr, domain.ErrTokenAlreadyUsed) {
		return domain.InviteToken{}, "", tokenErr
	}
	// A used link counts as accepted only while the membership it gave is there.
	businessName, err := s.repo.GetInvitingBusinessName(ctx, invite.BusinessID, invite.UserID)
	if err != nil {
		return domain.InviteToken{}, "", err
	}
	if tokenErr != nil {
		return domain.InviteToken{}, "", tokenErr
	}
	return invite, businessName, nil
}

// acceptTimeout bounds the writes of an accept once its link is claimed.
const acceptTimeout = 10 * time.Second

// AcceptInvite sets the user's password and marks the token as used.
func (s *Service) AcceptInvite(ctx context.Context, token, password string) (int64, error) {
	if err := passwordutils.ValidateStrength(password); err != nil {
		return 0, err
	}

	// Resolve and verify the business before the token is claimed: an
	// invitation whose tenant cannot be verified must not write anything at
	// all, so this runs ahead of every write below.
	invite, _, err := s.openInvite(ctx, token)
	if err != nil {
		if !domain.IsInviteRefusal(err) {
			logger.Ctx(ctx).Error("failed to look up the invitation to accept", logger.Error(err))
		}
		return 0, err
	}
	userID, businessID := invite.UserID, invite.BusinessID

	hash, err := passwordutils.HashPassword(password)
	if err != nil {
		return 0, err
	}

	// From here on the accept finishes on its own: a closed page or a dropped
	// connection must not leave it half done.
	ctx, cancel := context.WithTimeout(context.WithoutCancel(ctx), acceptTimeout)
	defer cancel()

	// Claim the token before writing anything: a concurrent accept loses the
	// atomic consume and never reaches the password write below.
	if err := s.repo.MarkInviteTokenUsed(ctx, token); err != nil {
		return 0, err
	}

	// The token is now claimed. A failure past this point must release the
	// claim: a consumed token plus a pending/email-unverified account is
	// unrecoverable for the invitee (sign-in is rejected as unverified and
	// re-accepting fails with ErrTokenAlreadyUsed), so the accept has to stay
	// retryable.
	failAccept := func(cause error) (int64, error) {
		// The steps may have used up their time, and this one still has to run.
		releaseCtx, cancelRelease := context.WithTimeout(context.WithoutCancel(ctx), acceptTimeout)
		defer cancelRelease()
		if releaseErr := s.repo.ReleaseInviteToken(releaseCtx, token); releaseErr != nil {
			logger.Ctx(ctx).Error("failed to release invite token after failed accept",
				logger.Int("user_id", int(userID)), logger.Error(releaseErr))
		}
		return 0, cause
	}

	if err := s.repo.SetPassword(ctx, userID, hash); err != nil {
		return failAccept(err)
	}

	if stateErr := s.repo.UpsertProvisioningState(ctx, userID, businessID, "invitation", "active", true, false); stateErr != nil {
		return failAccept(stateErr)
	}
	if activateErr := s.repo.ActivateNormalizedAuthorization(ctx, businessID, userID); activateErr != nil {
		return failAccept(activateErr)
	}
	invalidateUserScope(ctx, userID)
	s.recordAudit(ctx, businessID, userID, "member", userID, "member.joined", "Accepted their invitation")

	return userID, nil
}

// RequestAccess stores a pending access request from a staff user.
func (s *Service) RequestAccess(ctx context.Context, businessID, userID int64, app string) error {
	return s.repo.CreateAccessRequest(ctx, businessID, userID, app)
}

// NotifyAdminsOfAccessRequest sends an in-app notification to every admin and
// owner so the bell icon lights up immediately.
func (s *Service) NotifyAdminsOfAccessRequest(ctx context.Context, businessID int64, requesterName, app string) {
	if s.notifications == nil {
		return
	}
	recipients, err := s.repo.GetAdminsAndOwnerUserIDs(ctx, businessID)
	if err != nil || len(recipients) == 0 {
		return
	}
	_, ownerID, _ := s.repo.GetBusinessByID(ctx, businessID)
	title := requesterName + " wants access to " + strings.ToUpper(app)
	body := "Go to Team to review and approve."
	link := config.HubAppURL + "/team"
	for _, userID := range recipients {
		if notifyErr := s.notifications.CreateNotification(ctx, ownerID, businessID, userID, title, body, "info", link); notifyErr != nil {
			logger.Ctx(ctx).Warn("failed to create access-request notification",
				logger.Int("user_id", int(userID)), logger.Error(notifyErr))
		}
	}
}

// ListAccessRequests returns pending access requests for the given business.
// Only admins and owners may call this.
func (s *Service) ListAccessRequests(ctx context.Context, actorID, businessID int64) ([]domain.AccessRequest, error) {
	if _, err := s.requireTeamManager(ctx, actorID, businessID); err != nil {
		return nil, domain.ErrForbidden
	}
	return s.repo.ListAccessRequests(ctx, businessID)
}

// ApproveAccessRequest grants the requested app to the user and marks the request resolved.
func (s *Service) ApproveAccessRequest(ctx context.Context, actorID, businessID, requestID, targetUserID int64, app string) error {
	if _, ok := domain.ValidApps[app]; !ok {
		return domain.ErrPermissionNotFound
	}
	if _, err := s.requireTeamManager(ctx, actorID, businessID); err != nil {
		return domain.ErrForbidden
	}

	existing, err := s.repo.GetStaffUserByID(ctx, businessID, targetUserID)
	if err != nil {
		return err
	}
	apps := append([]string{}, existing.LicensedAppIDs...)
	for _, licensedApp := range apps {
		if licensedApp == app {
			return s.repo.ResolveAccessRequest(ctx, requestID, businessID, "approved")
		}
	}
	apps = append(apps, app)
	assignments := make([]domain.AppRoleAssignmentInput, 0, len(existing.PermissionProfileAssignments))
	for _, assignment := range existing.PermissionProfileAssignments {
		if assignment.GroupID != nil || assignment.Source != authorization.SourceExplicit {
			continue
		}
		assignments = append(assignments, domain.AppRoleAssignmentInput{
			AppID: string(assignment.AppID), RoleIDs: append([]int64{}, assignment.RoleIDs...),
			PrimaryRoleID: assignment.PrimaryRoleID, Source: string(authorization.SourceExplicit),
			Status: "active", Scopes: append([]authorization.Scope{}, assignment.Scopes...),
		})
	}
	groupIDs := make([]int64, 0, len(existing.Groups))
	for _, group := range existing.Groups {
		groupIDs = append(groupIDs, group.ID)
	}
	memberType := existing.MemberType
	if memberType == "" {
		memberType = "member"
	}
	if err := s.repo.UpsertNormalizedAuthorization(ctx, businessID, actorID, targetUserID, apps, memberType, "active", assignments, groupIDs); err != nil {
		return err
	}
	invalidateUserScope(ctx, targetUserID)
	if businessID != 0 {
		invalidateBusinessTeamScope(ctx, businessID)
	}
	s.recordAudit(ctx, businessID, actorID, "member", targetUserID, "member.access_granted",
		fmt.Sprintf("Granted %s access to %s", app, memberLabel(existing.FullName, existing.Email)))
	return s.repo.ResolveAccessRequest(ctx, requestID, businessID, "approved")
}

// GetBusinessOwnerEmail returns the email of the business owner.
func (s *Service) GetBusinessOwnerEmail(ctx context.Context, businessID int64) string {
	_, ownerID, err := s.repo.GetBusinessByID(ctx, businessID)
	if err != nil {
		return ""
	}
	email, _, _, err := s.repo.GetUserByID(ctx, ownerID)
	if err != nil {
		return ""
	}
	return email
}

// GetUserInfo returns email and full name for a user.
func (s *Service) GetUserInfo(ctx context.Context, userID int64) (string, string, error) {
	email, fullName, _, err := s.repo.GetUserByID(ctx, userID)
	return email, fullName, err
}

func (s *Service) IsOnboarded(ctx context.Context, userID int64) bool {
	return s.repo.IsOnboarded(ctx, userID)
}
