package domain

import (
	"testing"
	"time"
)

func TestValidateCreateCashMovementInput_RejectsMissingBusinessID(t *testing.T) {
	if err := ValidateCreateCashMovementInput(CreateCashMovementInput{
		BranchID: 1, SessionID: 2, EmployeeID: 3, Type: "cash_in", Amount: 100, PaymentMethod: PaymentMethodCash,
	}, time.Now()); err == nil {
		t.Fatal("expected error for missing business id")
	}
}

func TestValidateCreateCashMovementInput_RejectsMissingBranchID(t *testing.T) {
	if err := ValidateCreateCashMovementInput(CreateCashMovementInput{
		BusinessID: 1, SessionID: 2, EmployeeID: 3, Type: "cash_in", Amount: 100, PaymentMethod: PaymentMethodCash,
	}, time.Now()); err == nil {
		t.Fatal("expected error for missing branch id")
	}
}

func TestValidateCreateCashMovementInput_RejectsMissingSessionID(t *testing.T) {
	if err := ValidateCreateCashMovementInput(CreateCashMovementInput{
		BusinessID: 1, BranchID: 2, EmployeeID: 3, Type: "cash_in", Amount: 100, PaymentMethod: PaymentMethodCash,
	}, time.Now()); err == nil {
		t.Fatal("expected error for missing session id")
	}
}

func TestValidateCreateCashMovementInput_RejectsMissingEmployeeID(t *testing.T) {
	if err := ValidateCreateCashMovementInput(CreateCashMovementInput{
		BusinessID: 1, BranchID: 2, SessionID: 3, Type: "cash_in", Amount: 100, PaymentMethod: PaymentMethodCash,
	}, time.Now()); err == nil {
		t.Fatal("expected error for missing employee id")
	}
}

func TestValidateCreateCashMovementInput_RejectsZeroAmount(t *testing.T) {
	if err := ValidateCreateCashMovementInput(CreateCashMovementInput{
		BusinessID: 1, BranchID: 2, SessionID: 3, EmployeeID: 4, Type: "cash_in", Amount: 0, PaymentMethod: PaymentMethodCash,
	}, time.Now()); err == nil {
		t.Fatal("expected error for zero amount")
	}
}

func TestValidateCreateCashMovementInput_RejectsInvalidType(t *testing.T) {
	if err := ValidateCreateCashMovementInput(CreateCashMovementInput{
		BusinessID: 1, BranchID: 2, SessionID: 3, EmployeeID: 4, Type: "transfer", Amount: 50, PaymentMethod: PaymentMethodCash,
	}, time.Now()); err == nil {
		t.Fatal("expected error for invalid type")
	}
}

func TestValidateCreateCashMovementInput_AcceptsCashIn(t *testing.T) {
	if err := ValidateCreateCashMovementInput(CreateCashMovementInput{
		BusinessID: 1, BranchID: 2, SessionID: 3, EmployeeID: 4, Type: "cash_in", Amount: 100, PaymentMethod: PaymentMethodCash,
	}, time.Now()); err != nil {
		t.Fatalf("unexpected error: %v", err)
	}
}

func TestValidateCreateCashMovementInput_AcceptsCashOut(t *testing.T) {
	if err := ValidateCreateCashMovementInput(CreateCashMovementInput{
		BusinessID: 1, BranchID: 2, SessionID: 3, EmployeeID: 4, Type: "cash_out", Amount: 50, PaymentMethod: PaymentMethodCash,
	}, time.Now()); err != nil {
		t.Fatalf("unexpected error: %v", err)
	}
}

func TestValidateCreateCashMovementInput_RejectsCardUntilDrawerFiltersMethod(t *testing.T) {
	if err := ValidateCreateCashMovementInput(CreateCashMovementInput{
		BusinessID: 1, BranchID: 2, SessionID: 3, EmployeeID: 4, Type: TypeCashOut, Amount: 100, PaymentMethod: "card",
	}, time.Now()); err == nil {
		t.Fatal("expected card to be refused")
	}
}

func TestValidateCreateCashMovementInput_RejectsLegacyTypes(t *testing.T) {
	for _, legacy := range []string{"pickup", "adjustment"} {
		if err := ValidateCreateCashMovementInput(CreateCashMovementInput{
			BusinessID: 1, BranchID: 2, SessionID: 3, EmployeeID: 4, Type: legacy, Amount: 100, PaymentMethod: PaymentMethodCash,
		}, time.Now()); err == nil {
			t.Fatalf("expected %q to be refused", legacy)
		}
	}
}

func TestValidateCreateCashMovementInput_OccurredAt(t *testing.T) {
	now := time.Date(2026, 12, 12, 10, 0, 0, 0, time.UTC)
	offline := now.Add(-72 * time.Hour)
	if err := ValidateCreateCashMovementInput(CreateCashMovementInput{
		BusinessID: 1, BranchID: 2, SessionID: 3, EmployeeID: 4, Type: TypeDrop, Amount: 100, PaymentMethod: PaymentMethodCash, OccurredAt: &offline,
	}, now); err != nil {
		t.Fatalf("an entry made offline days ago must be accepted: %v", err)
	}
	future := now.Add(time.Hour)
	if err := ValidateCreateCashMovementInput(CreateCashMovementInput{
		BusinessID: 1, BranchID: 2, SessionID: 3, EmployeeID: 4, Type: TypeDrop, Amount: 100, PaymentMethod: PaymentMethodCash, OccurredAt: &future,
	}, now); err == nil {
		t.Fatal("expected an hour in the future to be refused")
	}
}

func TestNormalizeCurrency(t *testing.T) {
	cases := map[string]string{"usd": "USD", " lbp ": "LBP", "": ""}
	for in, want := range cases {
		got, err := NormalizeCurrency(in)
		if err != nil || got != want {
			t.Fatalf("NormalizeCurrency(%q) = %q, %v; want %q", in, got, err, want)
		}
	}
	for _, bad := range []string{"US", "USDT", "U5D"} {
		if _, err := NormalizeCurrency(bad); err == nil {
			t.Fatalf("NormalizeCurrency(%q) should fail", bad)
		}
	}
}
