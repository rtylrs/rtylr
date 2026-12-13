package domain

import (
	"testing"
	"time"
)

func TestRegisterOpenBillIsOverdue(t *testing.T) {
	today := time.Date(2026, 12, 13, 23, 30, 0, 0, time.UTC)
	day := func(d int) time.Time { return time.Date(2026, 12, d, 0, 0, 0, 0, time.UTC) }
	for _, tc := range []struct {
		name string
		bill RegisterOpenBill
		want bool
	}{
		{"due yesterday", RegisterOpenBill{Status: "pending", DueDate: day(12)}, true},
		{"due today, late in the day", RegisterOpenBill{Status: "pending", DueDate: day(13)}, false},
		{"due tomorrow", RegisterOpenBill{Status: "pending", DueDate: day(14)}, false},
		{"marked overdue by Finance", RegisterOpenBill{Status: "overdue", DueDate: day(20)}, true},
	} {
		t.Run(tc.name, func(t *testing.T) {
			if got := tc.bill.IsOverdue(today); got != tc.want {
				t.Fatalf("IsOverdue = %t, want %t", got, tc.want)
			}
		})
	}
}
