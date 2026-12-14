package application

import (
	"context"
	"errors"
	"testing"

	poscontract "github.com/voxire/onion/internal/contracts/pos"
)

type recordingCharger struct {
	calls             int
	businessID, order int64
	charge            poscontract.ChargedOrder
	err               error
}

func (c *recordingCharger) ChargePOSOrder(_ context.Context, businessID, orderID int64, charge poscontract.ChargedOrder) error {
	c.calls++
	c.businessID, c.order, c.charge = businessID, orderID, charge
	return c.err
}

// Right after the sale, the order's own charge reaches the customer's account.
func TestChargeAccount_SendsTheOrdersCharge(t *testing.T) {
	charger := &recordingCharger{}
	s := (&Service{}).WithAccountCharger(charger, func(_ context.Context, businessID, orderID int64) (poscontract.ChargedOrder, error) {
		return poscontract.ChargedOrder{CustomerID: 9, OrderNumber: "TAB-7", Total: "8.88"}, nil
	})
	s.chargeAccount(context.Background(), 4, 7)
	if charger.calls != 1 || charger.businessID != 4 || charger.order != 7 || charger.charge.OrderNumber != "TAB-7" {
		t.Fatalf("charger got %d calls for business %d order %d %+v, want one for business 4 order 7 TAB-7",
			charger.calls, charger.businessID, charger.order, charger.charge)
	}
}

// A failed charge or read never undoes the sale: the order's fact charges it
// later, so the call only logs.
func TestChargeAccount_FailuresAreLeftToTheFact(t *testing.T) {
	failing := &recordingCharger{err: errors.New("finance down")}
	s := (&Service{}).WithAccountCharger(failing, func(context.Context, int64, int64) (poscontract.ChargedOrder, error) {
		return poscontract.ChargedOrder{}, nil
	})
	s.chargeAccount(context.Background(), 4, 7)
	if failing.calls != 1 {
		t.Fatalf("charger calls = %d, want 1", failing.calls)
	}

	unread := &recordingCharger{}
	s = (&Service{}).WithAccountCharger(unread, func(context.Context, int64, int64) (poscontract.ChargedOrder, error) {
		return poscontract.ChargedOrder{}, errors.New("read failed")
	})
	s.chargeAccount(context.Background(), 4, 7)
	if unread.calls != 0 {
		t.Errorf("charger called %d times after a failed read, want 0", unread.calls)
	}

	(&Service{}).chargeAccount(context.Background(), 4, 7)
}
