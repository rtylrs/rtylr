// Package posoperator signs and checks the token that names the employee who
// signed in to a POS with their PIN.
//
// A POS device is logged in with one account, and employees take turns at it
// by entering their PIN. Without this token the server only ever sees the
// device account, so every entry would name whoever logged the device in. The
// token is issued by verify-pin and sent back with each Register entry, so the
// entry is recorded under the employee and checked against their own access.
package posoperator

import (
	"crypto/hmac"
	"crypto/sha256"
	"errors"
	"slices"
	"time"

	"github.com/golang-jwt/jwt/v5"
)

const (
	// Lifetime is one shift: the POS asks for the PIN again after it.
	Lifetime = 12 * time.Hour
	// Grace is how long after expiry an entry made while the token was valid
	// may still sync, so a till that was offline does not lose its entries.
	Grace = 7 * 24 * time.Hour
	// ClockSkew tolerates a device clock behind or ahead of ours. It matches
	// how far ahead a Register entry's occurred_at may be, so a fast till is
	// never accepted by one check and refused by the other.
	ClockSkew = 10 * time.Minute

	issuer   = "rtylr-pos-operator"
	audience = "pos-operator"
	// keyLabel derives this token's own signing key from the platform secret,
	// so an operator token can never verify as an access token, nor the
	// reverse, whatever either verifier checks.
	keyLabel = "rtylr/pos-operator/v1"
)

var (
	// ErrInvalid covers a bad signature, a malformed token and wrong claims.
	ErrInvalid = errors.New("pos operator token is invalid")
	// ErrExpired means the token cannot vouch for this entry any more: the
	// grace period has passed, or the entry was made outside the token's life.
	ErrExpired = errors.New("pos operator token has expired for this entry")
)

// Identity is who signed in, where, and on which device account.
type Identity struct {
	BusinessID   int64
	LocationID   int64
	UserID       int64
	POSUserID    int64
	DeviceUserID int64
	IssuedAt     time.Time
	ExpiresAt    time.Time
}

type claims struct {
	BusinessID   int64 `json:"bid"`
	LocationID   int64 `json:"lid"`
	UserID       int64 `json:"uid"`
	POSUserID    int64 `json:"puid"`
	DeviceUserID int64 `json:"did"`
	jwt.RegisteredClaims
}

// Signer issues and checks operator tokens.
type Signer struct {
	key []byte
	now func() time.Time
}

// NewSigner derives the operator signing key from the platform JWT secret.
func NewSigner(secret string) (*Signer, error) {
	if secret == "" {
		return nil, errors.New("pos operator signer needs a secret")
	}
	mac := hmac.New(sha256.New, []byte(secret))
	mac.Write([]byte(keyLabel))
	return &Signer{key: mac.Sum(nil), now: time.Now}, nil
}

// WithClock replaces the clock, for tests.
func (s *Signer) WithClock(now func() time.Time) *Signer {
	return &Signer{key: s.key, now: now}
}

// Issue signs a token for the employee, valid for Lifetime from now.
func (s *Signer) Issue(id Identity) (string, time.Time, error) {
	if id.BusinessID <= 0 || id.LocationID <= 0 || id.UserID <= 0 || id.POSUserID <= 0 || id.DeviceUserID <= 0 {
		return "", time.Time{}, ErrInvalid
	}
	issuedAt := s.now().UTC().Truncate(time.Second)
	expiresAt := issuedAt.Add(Lifetime)
	token := jwt.NewWithClaims(jwt.SigningMethodHS256, claims{
		BusinessID:   id.BusinessID,
		LocationID:   id.LocationID,
		UserID:       id.UserID,
		POSUserID:    id.POSUserID,
		DeviceUserID: id.DeviceUserID,
		RegisteredClaims: jwt.RegisteredClaims{
			Issuer:    issuer,
			Audience:  jwt.ClaimStrings{audience},
			IssuedAt:  jwt.NewNumericDate(issuedAt),
			ExpiresAt: jwt.NewNumericDate(expiresAt),
		},
	})
	signed, err := token.SignedString(s.key)
	if err != nil {
		return "", time.Time{}, err
	}
	return signed, expiresAt, nil
}

// Verify checks the token vouches for an entry made at occurredAt. A zero
// occurredAt means now. An expired token still vouches for an entry made
// while it was valid, for Grace after it expired.
func (s *Signer) Verify(raw string, occurredAt time.Time) (Identity, error) {
	parsed := &claims{}
	// Time claims are checked below by hand: the library would refuse every
	// expired token, and the grace period needs to accept some.
	parser := jwt.NewParser(jwt.WithValidMethods([]string{jwt.SigningMethodHS256.Alg()}), jwt.WithoutClaimsValidation())
	if _, err := parser.ParseWithClaims(raw, parsed, func(*jwt.Token) (any, error) { return s.key, nil }); err != nil {
		return Identity{}, ErrInvalid
	}
	if parsed.Issuer != issuer || !slices.Contains(parsed.Audience, audience) || parsed.IssuedAt == nil || parsed.ExpiresAt == nil {
		return Identity{}, ErrInvalid
	}
	if parsed.BusinessID <= 0 || parsed.LocationID <= 0 || parsed.UserID <= 0 || parsed.POSUserID <= 0 || parsed.DeviceUserID <= 0 {
		return Identity{}, ErrInvalid
	}
	issuedAt, expiresAt := parsed.IssuedAt.Time, parsed.ExpiresAt.Time
	if !expiresAt.After(issuedAt) || expiresAt.Sub(issuedAt) > Lifetime {
		return Identity{}, ErrInvalid
	}

	now := s.now()
	if now.After(expiresAt.Add(Grace)) {
		return Identity{}, ErrExpired
	}
	when := occurredAt
	if when.IsZero() {
		when = now
	}
	if when.Before(issuedAt.Add(-ClockSkew)) || when.After(expiresAt) || when.After(now.Add(ClockSkew)) {
		return Identity{}, ErrExpired
	}
	return Identity{
		BusinessID:   parsed.BusinessID,
		LocationID:   parsed.LocationID,
		UserID:       parsed.UserID,
		POSUserID:    parsed.POSUserID,
		DeviceUserID: parsed.DeviceUserID,
		IssuedAt:     issuedAt,
		ExpiresAt:    expiresAt,
	}, nil
}
