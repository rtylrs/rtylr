package recipe

import (
	"errors"
	"testing"
)

func TestQuantityTimesRoundsHalfAwayFromZero(t *testing.T) {
	cases := []struct {
		name       string
		line, sold Quantity
		want       Quantity
		tooLarge   bool
	}{
		{name: "whole units", line: 200, sold: 3000, want: 600},
		{name: "half a unit rounds the half up", line: 15, sold: 500, want: 8},
		{name: "below half rounds down", line: 1, sold: 400, want: 0},
		{name: "negative rounds away from zero", line: 15, sold: -500, want: -8},
		{name: "the largest storable result", line: 1000, sold: MaxQuantity, want: MaxQuantity},
		{name: "past the stock column", line: 2000, sold: MaxQuantity, tooLarge: true},
		{name: "past int64 is refused, not wrapped", line: MaxQuantity, sold: MaxQuantity, tooLarge: true},
	}
	for _, tc := range cases {
		t.Run(tc.name, func(t *testing.T) {
			got, err := tc.line.Times(tc.sold)
			if tc.tooLarge {
				if !errors.Is(err, ErrQuantityTooLarge) {
					t.Fatalf("%d x %d = %d, %v; want ErrQuantityTooLarge", tc.line, tc.sold, got, err)
				}
				return
			}
			if err != nil || got != tc.want {
				t.Fatalf("%d x %d = %d, %v; want %d", tc.line, tc.sold, got, err, tc.want)
			}
		})
	}
}

func TestQuantityParsingIsExact(t *testing.T) {
	for _, tc := range []struct {
		in   float64
		want Quantity
		ok   bool
	}{
		{in: 0.2, want: 200, ok: true},
		{in: 0.015, want: 15, ok: true},
		{in: 12, want: 12000, ok: true},
		{in: 0.0005, ok: false},
	} {
		got, err := QuantityFromFloat64(tc.in)
		if tc.ok && (err != nil || got != tc.want) {
			t.Fatalf("QuantityFromFloat64(%v) = %d, %v; want %d", tc.in, got, err, tc.want)
		}
		if !tc.ok && err == nil {
			t.Fatalf("QuantityFromFloat64(%v) accepted a fourth decimal as %d", tc.in, got)
		}
	}
	if got := Quantity(-1250).String(); got != "-1.250" {
		t.Fatalf("String() = %q, want -1.250", got)
	}
	if got := Quantity(200).String(); got != "0.200" {
		t.Fatalf("String() = %q, want 0.200", got)
	}
}
