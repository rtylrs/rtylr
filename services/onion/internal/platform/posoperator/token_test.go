package posoperator

import (
	"context"
	"errors"
	"strings"
	"testing"
	"time"

	"github.com/golang-jwt/jwt/v5"

	"github.com/voxire/onion/internal/platform/utils/jwtutils"
)

const testSecret = "operator-test-secret-not-real"

var shiftStart = time.Date(2026, 12, 12, 8, 0, 0, 0, time.UTC)

func employee() Identity {
	return Identity{BusinessID: 1001, LocationID: 3001, UserID: 1002, POSUserID: 51, DeviceUserID: 1000}
}

func signerAt(t *testing.T, at time.Time) *Signer {
	t.Helper()
	signer, err := NewSigner(testSecret)
	if err != nil {
		t.Fatalf("NewSigner: %v", err)
	}
	return signer.WithClock(func() time.Time { return at })
}

func issue(t *testing.T) string {
	t.Helper()
	token, expiresAt, err := signerAt(t, shiftStart).Issue(employee())
	if err != nil {
		t.Fatalf("Issue: %v", err)
	}
	if want := shiftStart.Add(Lifetime); !expiresAt.Equal(want) {
		t.Fatalf("expiresAt = %v, want %v", expiresAt, want)
	}
	return token
}

func TestVerifyReturnsTheEmployeeWhoSignedIn(t *testing.T) {
	token := issue(t)
	got, err := signerAt(t, shiftStart.Add(time.Hour)).Verify(token, time.Time{})
	if err != nil {
		t.Fatalf("Verify: %v", err)
	}
	want := employee()
	if got.BusinessID != want.BusinessID || got.LocationID != want.LocationID || got.UserID != want.UserID || got.POSUserID != want.POSUserID || got.DeviceUserID != want.DeviceUserID {
		t.Fatalf("Verify = %+v, want %+v", got, want)
	}
}

// The offline rule: an entry made during the shift still syncs up to Grace
// after the token expired, and an entry made after expiry never does.
func TestVerifyTimeWindow(t *testing.T) {
	token := issue(t)
	expiry := shiftStart.Add(Lifetime)
	cases := []struct {
		name       string
		now        time.Time
		occurredAt time.Time
		want       error
	}{
		{"made and sent during the shift", shiftStart.Add(2 * time.Hour), shiftStart.Add(time.Hour), nil},
		{"made in the shift, synced six days after expiry", expiry.Add(6 * 24 * time.Hour), shiftStart.Add(3 * time.Hour), nil},
		{"made in the shift, synced after the grace period", expiry.Add(Grace + time.Minute), shiftStart.Add(3 * time.Hour), ErrExpired},
		{"made after the token expired", expiry.Add(time.Hour), expiry.Add(time.Minute), ErrExpired},
		{"sent now, after expiry, with no entry time", expiry.Add(time.Minute), time.Time{}, ErrExpired},
		{"made before the employee signed in", shiftStart.Add(time.Hour), shiftStart.Add(-time.Hour), ErrExpired},
		{"device clock a little behind", shiftStart.Add(time.Minute), shiftStart.Add(-2 * time.Minute), nil},
		{"entry claims to be in the future", shiftStart.Add(time.Hour), shiftStart.Add(2 * time.Hour), ErrExpired},
		{"till clock seven minutes fast", shiftStart.Add(time.Hour), shiftStart.Add(time.Hour + 7*time.Minute), nil},
		{"till clock eleven minutes fast", shiftStart.Add(time.Hour), shiftStart.Add(time.Hour + 11*time.Minute), ErrExpired},
	}
	for _, tc := range cases {
		t.Run(tc.name, func(t *testing.T) {
			_, err := signerAt(t, tc.now).Verify(token, tc.occurredAt)
			if !errors.Is(err, tc.want) && !(err == nil && tc.want == nil) {
				t.Fatalf("Verify error = %v, want %v", err, tc.want)
			}
		})
	}
}

func TestVerifyRefusesATamperedToken(t *testing.T) {
	token := issue(t)
	parts := strings.Split(token, ".")
	other, _, err := signerAt(t, shiftStart).Issue(Identity{BusinessID: 5100, LocationID: 3002, UserID: 5201, POSUserID: 77, DeviceUserID: 5200})
	if err != nil {
		t.Fatalf("Issue: %v", err)
	}
	// Another business's claims under this token's signature.
	forged := strings.Split(other, ".")[0] + "." + strings.Split(other, ".")[1] + "." + parts[2]
	if _, err := signerAt(t, shiftStart).Verify(forged, time.Time{}); !errors.Is(err, ErrInvalid) {
		t.Fatalf("forged token error = %v, want ErrInvalid", err)
	}
	if _, err := signerAt(t, shiftStart).Verify("not-a-token", time.Time{}); !errors.Is(err, ErrInvalid) {
		t.Fatalf("garbage error = %v, want ErrInvalid", err)
	}
}

func TestVerifyRefusesAnotherSecret(t *testing.T) {
	token := issue(t)
	other, err := NewSigner("some-other-secret")
	if err != nil {
		t.Fatalf("NewSigner: %v", err)
	}
	if _, err := other.WithClock(func() time.Time { return shiftStart }).Verify(token, time.Time{}); !errors.Is(err, ErrInvalid) {
		t.Fatalf("error = %v, want ErrInvalid", err)
	}
}

// The derived key keeps the two token kinds apart in both directions.
func TestOperatorTokenIsNeverAnAccessToken(t *testing.T) {
	signer, err := NewSigner(testSecret)
	if err != nil {
		t.Fatalf("NewSigner: %v", err)
	}
	token, _, err := signer.Issue(employee())
	if err != nil {
		t.Fatalf("Issue: %v", err)
	}
	for _, iss := range []string{"onion-platform", "rtylr", issuer} {
		access := jwtutils.NewJWTHelper(testSecret, iss)
		if err := access.ValidateToken(context.Background(), token, &jwt.RegisteredClaims{}); err == nil {
			t.Fatalf("operator token validated as an access token with issuer %q", iss)
		}
	}

	// An access-style token signed with the platform secret itself, carrying
	// the operator issuer and claims, is still refused.
	forged := jwt.NewWithClaims(jwt.SigningMethodHS256, claims{
		BusinessID: 1001, LocationID: 3001, UserID: 1002, POSUserID: 51, DeviceUserID: 1000,
		RegisteredClaims: jwt.RegisteredClaims{
			Issuer:    issuer,
			Audience:  jwt.ClaimStrings{audience},
			IssuedAt:  jwt.NewNumericDate(time.Now()),
			ExpiresAt: jwt.NewNumericDate(time.Now().Add(time.Hour)),
		},
	})
	signed, err := forged.SignedString([]byte(testSecret))
	if err != nil {
		t.Fatalf("sign: %v", err)
	}
	if _, err := signer.Verify(signed, time.Time{}); !errors.Is(err, ErrInvalid) {
		t.Fatalf("token signed with the raw secret error = %v, want ErrInvalid", err)
	}
}

func TestVerifyRefusesALifetimeLongerThanAShift(t *testing.T) {
	signer := signerAt(t, shiftStart)
	long := jwt.NewWithClaims(jwt.SigningMethodHS256, claims{
		BusinessID: 1001, LocationID: 3001, UserID: 1002, POSUserID: 51, DeviceUserID: 1000,
		RegisteredClaims: jwt.RegisteredClaims{
			Issuer:    issuer,
			Audience:  jwt.ClaimStrings{audience},
			IssuedAt:  jwt.NewNumericDate(shiftStart),
			ExpiresAt: jwt.NewNumericDate(shiftStart.Add(30 * 24 * time.Hour)),
		},
	})
	signed, err := long.SignedString(signer.key)
	if err != nil {
		t.Fatalf("sign: %v", err)
	}
	if _, err := signer.Verify(signed, time.Time{}); !errors.Is(err, ErrInvalid) {
		t.Fatalf("error = %v, want ErrInvalid", err)
	}
}

func TestIssueRefusesAnIncompleteIdentity(t *testing.T) {
	missing := employee()
	missing.DeviceUserID = 0
	if _, _, err := signerAt(t, shiftStart).Issue(missing); !errors.Is(err, ErrInvalid) {
		t.Fatalf("error = %v, want ErrInvalid", err)
	}
	if _, err := NewSigner(""); err == nil {
		t.Fatal("NewSigner with no secret succeeded")
	}
}
