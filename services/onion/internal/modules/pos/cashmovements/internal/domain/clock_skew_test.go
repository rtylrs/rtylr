package domain

import (
	"testing"

	"github.com/voxire/onion/internal/platform/posoperator"
)

// A Register entry's occurred_at passes both the entry validator and the PIN
// token check. If their clock allowances drift apart, a till running a few
// minutes fast is accepted by one and refused by the other, and the cashier
// is told their PIN sign-in expired when it did not.
func TestEntryAndPINTokenAllowTheSameClockSkew(t *testing.T) {
	if maxClockSkew != posoperator.ClockSkew {
		t.Fatalf("entry allows %s, PIN token allows %s: keep them equal", maxClockSkew, posoperator.ClockSkew)
	}
}
