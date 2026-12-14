package domain

import (
	"errors"
	"fmt"
)

// ErrCashExceedsTotal rejects a payment that claims more cash went into the
// drawer than the order costs. Change goes back to the customer, so the drawer
// can keep at most the total.
var ErrCashExceedsTotal = errors.New("cash part is more than the order total")

// ErrCashContradictsMethod rejects a cash part that disagrees with the
// payment method. The POS records a split under the tender that covered the
// largest share, so a cash payment holds some cash, and any other method holds
// at most half its total in cash (more, and cash would be the largest share).
// A cash-led split can hold less than half: $40 cash, $30 card and $30 gift
// card is recorded as cash. An even split may go either way.
var ErrCashContradictsMethod = errors.New("cash part contradicts the payment method")

// ErrOnAccountNeedsCustomer refuses to put an order on account when it has no
// customer to owe it.
var ErrOnAccountNeedsCustomer = errors.New("an order on account needs a customer")

// ErrOnAccountNothingOwed refuses to put an order on account when its total is
// not above zero, such as a fully discounted cart: there is nothing for the
// customer to owe, and Finance takes no invoice for nothing.
var ErrOnAccountNothingOwed = errors.New("an order on account needs a total above zero")

// ErrOnAccountNotRefundable refuses a till refund of an order on account: no
// money came in, so none can go out of the drawer. What the customer owes is
// corrected on their account instead.
var ErrOnAccountNotRefundable = errors.New("an order on account is not refunded from the drawer")

// DrawerCash is the part of an order's payment that stays in the drawer.
//
// A split tender reports its cash share. Without one the payment was a single
// method, so a cash sale keeps its whole total and any other method keeps none:
// that is how the drawer counted every order before split tenders reported
// their cash, which keeps an older POS build's sales counted the same way.
func DrawerCash(total float64, method PaymentMethod, cashAmount *float64) (float64, error) {
	if method == PaymentMethodOnAccount {
		// Half a cent: the smallest total a two decimal order can owe.
		if total < 0.005 {
			return 0, ErrOnAccountNothingOwed
		}
		// Nothing is paid now, so nothing reaches the drawer.
		if cashAmount != nil && *cashAmount != 0 {
			return 0, fmt.Errorf("%w: on account with cash part (%.2f)", ErrCashContradictsMethod, *cashAmount)
		}
		return 0, nil
	}
	if cashAmount == nil {
		if method == PaymentMethodCash {
			return total, nil
		}
		return 0, nil
	}
	if *cashAmount < 0 {
		return 0, fmt.Errorf("cash part cannot be negative: %.2f", *cashAmount)
	}
	// Half a cent of slack absorbs float rounding in a total summed from tenders.
	if *cashAmount > total+0.005 {
		return 0, fmt.Errorf("%w: cash part (%.2f), total (%.2f)", ErrCashExceedsTotal, *cashAmount, total)
	}
	cashLed := method == PaymentMethodCash
	if (cashLed && *cashAmount <= 0) || (!cashLed && *cashAmount > total/2+0.005) {
		return 0, fmt.Errorf("%w: %s with cash part (%.2f) of total (%.2f)", ErrCashContradictsMethod, method, *cashAmount, total)
	}
	return *cashAmount, nil
}
