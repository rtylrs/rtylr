package domain

import (
	"errors"
	"strings"
	"testing"
)

func TestDefaultsAreTheBuiltInCodesInOrder(t *testing.T) {
	refund := Defaults(KindRefund)
	want := []string{"customer_complaint", "wrong_item", "quality_issue", "service_delay", "manager_decision"}
	if refund.Version != 0 || len(refund.Reasons) != len(want) {
		t.Fatalf("refund defaults = %+v, want version 0 and %d reasons", refund, len(want))
	}
	for i, code := range want {
		if refund.Reasons[i] != (Reason{Code: code}) {
			t.Fatalf("refund reason %d = %+v, want code %s", i, refund.Reasons[i], code)
		}
	}
	for _, kind := range []string{KindVoid, KindRefund, KindDiscount, KindCash} {
		if !KnownKind(kind) || len(Defaults(kind).Reasons) == 0 {
			t.Fatalf("%s has no built-in reasons", kind)
		}
	}
	copied := BuiltIn(KindRefund)
	copied[0] = "changed"
	if BuiltIn(KindRefund)[0] != "customer_complaint" {
		t.Fatal("BuiltIn hands out the list itself, so a caller can change it")
	}
	if KnownKind("waste") {
		t.Fatal("waste has no list yet")
	}
}

func TestNormalizeKeepsOrderAndTrimsLabels(t *testing.T) {
	got, err := Normalize(KindVoid, []Reason{{Label: "  Spilled drink "}, {Code: "customer_left"}})
	if err != nil {
		t.Fatal(err)
	}
	if len(got) != 2 || got[0] != (Reason{Label: "Spilled drink"}) || got[1] != (Reason{Code: "customer_left"}) {
		t.Fatalf("normalized = %+v", got)
	}
	empty, err := Normalize(KindVoid, nil)
	if err != nil || len(empty) != 0 {
		t.Fatalf("an empty list leaves only Other: %+v, %v", empty, err)
	}
}

func TestNormalizeRefuses(t *testing.T) {
	many := make([]Reason, MaxReasons+1)
	for i := range many {
		many[i] = Reason{Label: strings.Repeat("x", i+1)}
	}
	cases := []struct {
		name    string
		kind    string
		reasons []Reason
		want    error
	}{
		{"unknown list", "waste", nil, ErrUnknownKind},
		{"too many", KindVoid, many, ErrTooManyReasons},
		{"neither code nor label", KindVoid, []Reason{{Label: "   "}}, ErrReasonShape},
		{"both code and label", KindVoid, []Reason{{Code: "customer_left", Label: "Left"}}, ErrReasonShape},
		{"another list's code", KindVoid, []Reason{{Code: "wrong_item"}}, ErrUnknownCode},
		{"an order reason for cash", KindCash, []Reason{{Code: "customer_left"}}, ErrUnknownCode},
		{"made-up code", KindRefund, []Reason{{Code: "other"}}, ErrUnknownCode},
		{"too long", KindDiscount, []Reason{{Label: strings.Repeat("é", MaxLabelLength+1)}}, ErrLabelLength},
		{"other written out", KindDiscount, []Reason{{Label: " OTHER "}}, ErrReservedReason},
		{"same code twice", KindRefund, []Reason{{Code: "wrong_item"}, {Code: "wrong_item"}}, ErrDuplicateReason},
		{"same label in another case", KindRefund, []Reason{{Label: "Cold food"}, {Label: "cold FOOD"}}, ErrDuplicateReason},
	}
	for _, tc := range cases {
		t.Run(tc.name, func(t *testing.T) {
			if _, err := Normalize(tc.kind, tc.reasons); !errors.Is(err, tc.want) {
				t.Fatalf("err = %v, want %v", err, tc.want)
			}
		})
	}
	if _, err := Normalize(KindDiscount, []Reason{{Label: strings.Repeat("é", MaxLabelLength)}}); err != nil {
		t.Fatalf("a label of exactly %d characters is refused: %v", MaxLabelLength, err)
	}
}
