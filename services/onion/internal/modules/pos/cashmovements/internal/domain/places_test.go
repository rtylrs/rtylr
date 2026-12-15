package domain

import "testing"

func TestResolvePlaces(t *testing.T) {
	const session, location = int64(7), int64(3)
	cases := []struct {
		name, entryType, source, method string
		from, to                        string
		fromID, toID                    int64
	}{
		{"drop goes from the drawer to the safe", TypeDrop, "", PaymentMethodCash, PlaceDrawer, PlaceSafe, session, location},
		{"cash out leaves the drawer", TypeCashOut, "", PaymentMethodCash, PlaceDrawer, PlaceOutside, session, 0},
		{"cash in comes from outside by default", TypeCashIn, "", PaymentMethodCash, PlaceOutside, PlaceDrawer, 0, session},
		{"cash in from outside", TypeCashIn, PlaceOutside, PaymentMethodCash, PlaceOutside, PlaceDrawer, 0, session},
		{"cash in from the safe", TypeCashIn, PlaceSafe, PaymentMethodCash, PlaceSafe, PlaceDrawer, location, session},
		{"a customer paying cash fills the drawer", TypeCustomerPayment, "", PaymentMethodCash, PlaceOutside, PlaceDrawer, 0, session},
		{"a customer depositing cash fills the drawer", TypeCustomerDeposit, "", PaymentMethodCash, PlaceOutside, PlaceDrawer, 0, session},
		{"a customer paying by card leaves the drawer alone", TypeCustomerPayment, "", PaymentMethodCard, PlaceOutside, PlaceOutside, 0, 0},
		{"a customer depositing by Whish leaves the drawer alone", TypeCustomerDeposit, "", PaymentMethodWhish, PlaceOutside, PlaceOutside, 0, 0},
		{"a customer paying by OMT leaves the drawer alone", TypeCustomerPayment, "", PaymentMethodOMT, PlaceOutside, PlaceOutside, 0, 0},
	}
	for _, c := range cases {
		t.Run(c.name, func(t *testing.T) {
			from, to, err := ResolvePlaces(c.entryType, c.source, c.method, session, location)
			if err != nil {
				t.Fatal(err)
			}
			if from.Kind != c.from || to.Kind != c.to {
				t.Fatalf("places %s -> %s, want %s -> %s", from.Kind, to.Kind, c.from, c.to)
			}
			if got := idOf(from); got != c.fromID {
				t.Fatalf("from id %d, want %d", got, c.fromID)
			}
			if got := idOf(to); got != c.toID {
				t.Fatalf("to id %d, want %d", got, c.toID)
			}
		})
	}
}

func TestResolvePlacesRefusesSourceTheTypeCannotHave(t *testing.T) {
	for _, c := range []struct{ entryType, source string }{
		{TypeDrop, PlaceSafe},
		{TypeCashOut, PlaceOutside},
		{TypeCashIn, PlaceDrawer},
		{TypeCashIn, "bank"},
		{TypeCustomerPayment, PlaceSafe},
		{TypeCustomerDeposit, PlaceOutside},
		{"float", ""},
	} {
		if _, _, err := ResolvePlaces(c.entryType, c.source, PaymentMethodCash, 1, 1); err == nil {
			t.Fatalf("%s from %q: want an error", c.entryType, c.source)
		}
	}
}

func idOf(p Place) int64 {
	if p.ID == nil {
		return 0
	}
	return *p.ID
}
