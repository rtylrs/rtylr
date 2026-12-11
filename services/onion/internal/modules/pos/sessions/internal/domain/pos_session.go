package domain

import (
	"errors"
	"time"

	"github.com/voxire/onion/internal/platform/money"
)

var (
	ErrSessionNotFound    = errors.New("session not found")
	ErrSessionAlreadyOpen = errors.New("an open session already exists")
	ErrLocationNotFound   = errors.New("location not found")
)

type Session struct {
	ID           int64
	OwnerID      int64
	BusinessID   int64
	LocationID   *int64
	StaffID      *int64
	OpeningFloat float64
	ClosingFloat float64
	TotalSales   float64
	Status       string
	OpenedAt     time.Time
	ClosedAt     *time.Time
	CreatedAt    time.Time
}

type OpenSessionInput struct {
	OwnerID      int64
	BusinessID   int64
	LocationID   *int64
	StaffID      *int64
	OpeningFloat float64
}

type CloseSessionInput struct {
	ID           int64
	OwnerID      int64
	BusinessID   int64
	StaffID      int64
	ClosingFloat float64
	// ExpectedCash is set by the service from SessionCash, never by callers.
	ExpectedCash money.Amount
}
