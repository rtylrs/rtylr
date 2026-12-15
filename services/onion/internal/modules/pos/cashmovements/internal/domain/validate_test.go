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

func TestValidateCreateCashMovementInput_RejectsCardOffCustomerEntries(t *testing.T) {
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

func customerEntry(entryType, method string) CreateCashMovementInput {
	key := "customer-entry-1"
	return CreateCashMovementInput{
		BusinessID: 1, BranchID: 2, SessionID: 3, EmployeeID: 4, CustomerID: 9,
		Type: entryType, Amount: 25_500, PaymentMethod: method, ClientEntryID: &key,
	}
}

func TestValidateCreateCashMovementInput_AcceptsCustomerEntriesByEveryMethod(t *testing.T) {
	for _, entryType := range []string{TypeCustomerPayment, TypeCustomerDeposit} {
		for _, method := range []string{PaymentMethodCash, PaymentMethodCard, PaymentMethodWhish, PaymentMethodOMT} {
			if err := ValidateCreateCashMovementInput(customerEntry(entryType, method), time.Now()); err != nil {
				t.Fatalf("%s by %s: %v", entryType, method, err)
			}
		}
	}
}

func TestValidateCreateCashMovementInput_CustomerEntryNeedsACustomer(t *testing.T) {
	for _, entryType := range []string{TypeCustomerPayment, TypeCustomerDeposit} {
		input := customerEntry(entryType, PaymentMethodCash)
		input.CustomerID = 0
		if err := ValidateCreateCashMovementInput(input, time.Now()); err == nil {
			t.Fatalf("%s with no customer: want an error", entryType)
		}
	}
}

func TestValidateCreateCashMovementInput_RefusesACustomerOnOtherEntries(t *testing.T) {
	for _, entryType := range []string{TypeDrop, TypeCashIn, TypeCashOut} {
		input := customerEntry(entryType, PaymentMethodCash)
		if err := ValidateCreateCashMovementInput(input, time.Now()); err == nil {
			t.Fatalf("%s with a customer: want an error", entryType)
		}
	}
}

func TestValidateCreateCashMovementInput_RefusesWalletsOffCustomerEntries(t *testing.T) {
	for _, entryType := range []string{TypeDrop, TypeCashIn, TypeCashOut} {
		for _, method := range []string{PaymentMethodCard, PaymentMethodWhish, PaymentMethodOMT} {
			if err := ValidateCreateCashMovementInput(CreateCashMovementInput{
				BusinessID: 1, BranchID: 2, SessionID: 3, EmployeeID: 4, Type: entryType, Amount: 100, PaymentMethod: method,
			}, time.Now()); err == nil {
				t.Fatalf("%s by %s: want an error", entryType, method)
			}
		}
	}
	if err := ValidateCreateCashMovementInput(customerEntry(TypeCustomerPayment, "cheque"), time.Now()); err == nil {
		t.Fatal("a customer payment by cheque: want an error")
	}
}

func TestValidateCreateCashMovementInput_CustomerPaymentCarriesCents(t *testing.T) {
	payment := customerEntry(TypeCustomerPayment, PaymentMethodCash)
	payment.Amount = 1_005
	if err := ValidateCreateCashMovementInput(payment, time.Now()); err == nil {
		t.Fatal("a customer payment of 1.005: want an error, invoices are kept in cents")
	}
	deposit := customerEntry(TypeCustomerDeposit, PaymentMethodCash)
	deposit.Amount = 1_005
	if err := ValidateCreateCashMovementInput(deposit, time.Now()); err != nil {
		t.Fatalf("a deposit keeps three decimals: %v", err)
	}
}

func TestValidateCreateCashMovementInput_CustomerEntryNeedsItsClientEntryID(t *testing.T) {
	input := customerEntry(TypeCustomerDeposit, PaymentMethodCash)
	input.ClientEntryID = nil
	if err := ValidateCreateCashMovementInput(input, time.Now()); err == nil {
		t.Fatal("a customer deposit with no client entry id: want an error")
	}
}
