package domain

import (
	"errors"
	"time"
)

var ErrReceiptNotFound = errors.New("receipt not found")

type PaymentStatus string

const (
	PaymentStatusUnpaid   PaymentStatus = "unpaid"
	PaymentStatusPartial  PaymentStatus = "partial"
	PaymentStatusPaid     PaymentStatus = "paid"
	PaymentStatusRefunded PaymentStatus = "refunded"
)

const (
	PaymentMethodCash      = "cash"
	PaymentMethodOnAccount = "on_account"
)

type Receipt struct {
	ID           int64
	OrderNumber  string
	CustomerName string
	Total        float64
	// PaymentMethod is "cash" by default, also on an order nobody has paid.
	PaymentMethod string
	PaymentStatus PaymentStatus
	// AmountPaid includes ChangeDue. It is 0 on an order paid online or put on account.
	AmountPaid float64
	ChangeDue  float64
	// PaidAt is the date of the order when PaidAtRecorded is false.
	PaidAt         time.Time
	PaidAtRecorded bool
	BusinessID     int64
}

// AmountKept is what the customer has paid, without the change handed back.
func (r Receipt) AmountKept() float64 {
	return max(r.AmountPaid-r.ChangeDue, 0)
}

// BalanceDue is what is left to pay on a partly paid order.
func (r Receipt) BalanceDue() float64 {
	return max(r.Total-r.AmountKept(), 0)
}
