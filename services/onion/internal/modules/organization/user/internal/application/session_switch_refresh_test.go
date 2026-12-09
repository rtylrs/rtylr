package application

import (
	"context"
	"errors"
	"fmt"
	"testing"
	"time"

	"github.com/voxire/onion/internal/modules/organization/user/internal/domain"
	"github.com/voxire/onion/internal/platform/utils/jwtutils"
	"github.com/voxire/onion/internal/testutil"
)

func TestSessionLifecycle_SwitchRefreshAccessRevokedAndSignOut(t *testing.T) {
	db := testutil.OpenDB(t)
	ctx := context.Background()
	ctx = context.WithValue(ctx, jwtutils.JWTSecretKey, "test-secret")
	ctx = context.WithValue(ctx, jwtutils.JWTDurationKey, time.Hour)

	service := newTestService(db, "")
	if !service.Initialize(ctx) {
		t.Fatal("failed to initialize jwt helper")
	}

	now := time.Now().UnixNano()
	userID, err := service.repo.CreateUser(ctx, &domain.User{
		Email:        fmt.Sprintf("r1-user+%d@example.com", now),
		PasswordHash: "hash",
		FullName:     "R1 Lifecycle User",
	})
	if err != nil {
		t.Fatalf("CreateUser: %v", err)
	}
	otherOwnerID, err := service.repo.CreateUser(ctx, &domain.User{
		Email:        fmt.Sprintf("r1-ownerb+%d@example.com", now),
		PasswordHash: "hash",
		FullName:     "R1 Owner B",
	})
	if err != nil {
		t.Fatalf("CreateUser ownerB: %v", err)
	}

	bizA, err := service.repo.CreateBusiness(ctx, fmt.Sprintf("R1 Biz A %d", now), userID)
	if err != nil {
		t.Fatalf("CreateBusiness A: %v", err)
	}
	bizB, err := service.repo.CreateBusiness(ctx, fmt.Sprintf("R1 Biz B %d", now), otherOwnerID)
	if err != nil {
		t.Fatalf("CreateBusiness B: %v", err)
	}
	bizC, err := service.repo.CreateBusiness(ctx, fmt.Sprintf("R1 Biz C %d", now), otherOwnerID)
	if err != nil {
		t.Fatalf("CreateBusiness C: %v", err)
	}
	if err := service.repo.SetUserBusinessID(ctx, userID, bizA); err != nil {
		t.Fatalf("SetUserBusinessID A: %v", err)
	}
	if err := service.repo.SetUserBusinessID(ctx, otherOwnerID, bizB); err != nil {
		t.Fatalf("SetUserBusinessID B: %v", err)
	}
	if _, err := db.ExecContext(ctx, `
		INSERT INTO authorization_business_members (business_id, user_id, status)
		VALUES (?, ?, 'active')`, bizB, userID); err != nil {
		t.Fatalf("grant membership in bizB: %v", err)
	}

	t.Cleanup(func() {
		c := context.Background()
		_, _ = db.ExecContext(c, "DELETE FROM user_sessions WHERE user_id IN (?, ?)", userID, otherOwnerID)
		_, _ = db.ExecContext(c, "DELETE FROM authorization_business_members WHERE business_id IN (?, ?, ?) AND user_id IN (?, ?)", bizA, bizB, bizC, userID, otherOwnerID)
		_, _ = db.ExecContext(c, "UPDATE users SET business_id = NULL WHERE id IN (?, ?)", userID, otherOwnerID)
		_, _ = db.ExecContext(c, "DELETE FROM businesses WHERE id IN (?, ?, ?)", bizA, bizB, bizC)
		_ = service.repo.DeleteUser(c, userID)
		_ = service.repo.DeleteUser(c, otherOwnerID)
	})

	// 1. Sign-in: session binds to home business A and mints JWT with SessionID.
	session1ID, refresh1, err := service.CreateSession(ctx, userID, "email", "127.0.0.1", "device-1")
	if err != nil {
		t.Fatalf("CreateSession 1: %v", err)
	}
	if session1ID <= 0 {
		t.Fatalf("session1ID = %d, want > 0", session1ID)
	}
	signInToken, err := service.GenerateTokenWithSessionAndPlatform(ctx, userID, session1ID, 0, nil)
	if err != nil {
		t.Fatalf("GenerateTokenWithSessionAndPlatform: %v", err)
	}
	signInClaims, err := service.ValidateToken(ctx, signInToken)
	if err != nil {
		t.Fatalf("ValidateToken(signIn): %v", err)
	}
	if signInClaims.BusinessID != bizA || signInClaims.SessionID != session1ID {
		t.Fatalf("sign-in claims = (biz=%d, sess=%d), want (%d, %d)", signInClaims.BusinessID, signInClaims.SessionID, bizA, session1ID)
	}

	// Second independent sign-in session stays on home business A.
	session2ID, refresh2, err := service.CreateSession(ctx, userID, "email", "127.0.0.2", "device-2")
	if err != nil {
		t.Fatalf("CreateSession 2: %v", err)
	}

	// 2. Refresh before any switch keeps home business A.
	refreshedA, err := service.RefreshSession(ctx, refresh1, nil)
	if err != nil {
		t.Fatalf("RefreshSession (before switch): %v", err)
	}
	claimsA, err := service.ValidateToken(ctx, refreshedA)
	if err != nil {
		t.Fatalf("ValidateToken(refreshedA): %v", err)
	}
	if claimsA.BusinessID != bizA || claimsA.SessionID != session1ID {
		t.Fatalf("refresh before switch = (biz=%d, sess=%d), want (%d, %d)", claimsA.BusinessID, claimsA.SessionID, bizA, session1ID)
	}

	// 3. Switch to unauthorized business C is denied.
	if _, err := service.SwitchBusiness(ctx, userID, bizC, session1ID, ""); !errors.Is(err, ErrBusinessAccessDenied) {
		t.Fatalf("SwitchBusiness(bizC) = %v, want ErrBusinessAccessDenied", err)
	}

	// 4. Switch session 1 to business B, force token expiry, and refresh:
	// refreshed token MUST carry business B and preserve session1ID.
	switchedToken, err := service.SwitchBusiness(ctx, userID, bizB, session1ID, "")
	if err != nil {
		t.Fatalf("SwitchBusiness(bizB): %v", err)
	}
	switchedClaims, err := service.ValidateToken(ctx, switchedToken)
	if err != nil {
		t.Fatalf("ValidateToken(switched): %v", err)
	}
	if switchedClaims.BusinessID != bizB || switchedClaims.SessionID != session1ID {
		t.Fatalf("switched claims = (biz=%d, sess=%d), want (%d, %d)", switchedClaims.BusinessID, switchedClaims.SessionID, bizB, session1ID)
	}

	expiredCtx := context.WithValue(ctx, jwtutils.JWTDurationKey, -time.Minute)
	expiredSvc := newTestService(db, "")
	if !expiredSvc.Initialize(expiredCtx) {
		t.Fatal("failed to initialize expired jwt helper")
	}
	expiredToken, err := expiredSvc.JWT.CreateJWT(&AccessTokenClaims{
		UserID:     userID,
		BusinessID: bizB,
		SessionID:  session1ID,
	})
	if err != nil {
		t.Fatalf("create expired jwt: %v", err)
	}
	if _, err := service.ValidateToken(ctx, expiredToken); err == nil {
		t.Fatal("expected expired token validation to fail")
	}

	refreshedB, err := service.RefreshSession(ctx, refresh1, nil)
	if err != nil {
		t.Fatalf("RefreshSession (after switch): %v", err)
	}
	claimsB, err := service.ValidateToken(ctx, refreshedB)
	if err != nil {
		t.Fatalf("ValidateToken(refreshedB): %v", err)
	}
	if claimsB.BusinessID != bizB || claimsB.SessionID != session1ID {
		t.Fatalf("refresh after switch = (biz=%d, sess=%d), want (%d, %d)", claimsB.BusinessID, claimsB.SessionID, bizB, session1ID)
	}

	// Device 2's session is unaffected by device 1's switch.
	refreshedDev2, err := service.RefreshSession(ctx, refresh2, nil)
	if err != nil {
		t.Fatalf("RefreshSession(device 2): %v", err)
	}
	claimsDev2, err := service.ValidateToken(ctx, refreshedDev2)
	if err != nil {
		t.Fatalf("ValidateToken(device 2): %v", err)
	}
	if claimsDev2.BusinessID != bizA || claimsDev2.SessionID != session2ID {
		t.Fatalf("device 2 refresh = (biz=%d, sess=%d), want (%d, %d)", claimsDev2.BusinessID, claimsDev2.SessionID, bizA, session2ID)
	}

	// Pre-session-id fallback: switching with sessionID=0 and refreshToken still updates session 2.
	fallbackToken, err := service.SwitchBusiness(ctx, userID, bizB, 0, refresh2)
	if err != nil {
		t.Fatalf("SwitchBusiness(fallback refresh2): %v", err)
	}
	fallbackClaims, err := service.ValidateToken(ctx, fallbackToken)
	if err != nil {
		t.Fatalf("ValidateToken(fallback): %v", err)
	}
	if fallbackClaims.BusinessID != bizB || fallbackClaims.SessionID != session2ID {
		t.Fatalf("fallback switch = (biz=%d, sess=%d), want (%d, %d)", fallbackClaims.BusinessID, fallbackClaims.SessionID, bizB, session2ID)
	}
	refreshedDev2B, err := service.RefreshSession(ctx, refresh2, nil)
	if err != nil {
		t.Fatalf("RefreshSession(device 2 after fallback switch): %v", err)
	}
	claimsDev2B, err := service.ValidateToken(ctx, refreshedDev2B)
	if err != nil {
		t.Fatalf("ValidateToken(device 2 B): %v", err)
	}
	if claimsDev2B.BusinessID != bizB {
		t.Fatalf("device 2 refresh after fallback switch = %d, want %d", claimsDev2B.BusinessID, bizB)
	}

	// 5. Access removed then refresh: revoking membership in bizB refuses refresh (fail-closed).
	if _, err := db.ExecContext(ctx, `
		UPDATE authorization_business_members SET status = 'revoked'
		WHERE business_id = ? AND user_id = ?`, bizB, userID); err != nil {
		t.Fatalf("revoke bizB membership: %v", err)
	}
	if _, err := service.RefreshSession(ctx, refresh1, nil); !errors.Is(err, ErrInvalidCredentials) {
		t.Fatalf("RefreshSession after bizB access removed = %v, want ErrInvalidCredentials", err)
	}

	// Restore bizB access so we can test explicit sign-out cleanly.
	if _, err := db.ExecContext(ctx, `
		UPDATE authorization_business_members SET status = 'active'
		WHERE business_id = ? AND user_id = ?`, bizB, userID); err != nil {
		t.Fatalf("restore bizB membership: %v", err)
	}

	// 6. Sign-out revokes the session: both RefreshSession and SwitchBusiness fail with ErrInvalidCredentials.
	if err := service.RevokeSession(ctx, refresh1); err != nil {
		t.Fatalf("RevokeSession: %v", err)
	}
	if _, err := service.RefreshSession(ctx, refresh1, nil); !errors.Is(err, ErrInvalidCredentials) {
		t.Fatalf("RefreshSession after sign-out = %v, want ErrInvalidCredentials", err)
	}
	if _, err := service.SwitchBusiness(ctx, userID, bizA, session1ID, ""); !errors.Is(err, ErrInvalidCredentials) {
		t.Fatalf("SwitchBusiness after sign-out = %v, want ErrInvalidCredentials", err)
	}

	// 7. Legacy session row with NULL active_business_id still refreshes to home business A.
	if _, err := db.ExecContext(ctx, `UPDATE user_sessions SET active_business_id = NULL WHERE id = ?`, session2ID); err != nil {
		t.Fatalf("clear active_business_id for legacy test: %v", err)
	}
	legacyRefreshed, err := service.RefreshSession(ctx, refresh2, nil)
	if err != nil {
		t.Fatalf("RefreshSession(legacy NULL active_business_id): %v", err)
	}
	legacyClaims, err := service.ValidateToken(ctx, legacyRefreshed)
	if err != nil {
		t.Fatalf("ValidateToken(legacy): %v", err)
	}
	if legacyClaims.BusinessID != bizA {
		t.Fatalf("legacy NULL session refresh business = %d, want home %d", legacyClaims.BusinessID, bizA)
	}
}
