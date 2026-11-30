package application

import "strings"

// TypeLabel is a request's kind as people read it: vacation is Vacation.
func TypeLabel(t string) string {
	switch strings.ToLower(strings.TrimSpace(t)) {
	case "vacation":
		return "Vacation"
	case "sick":
		return "Sick"
	case "personal":
		return "Personal"
	case "unpaid":
		return "Unpaid"
	case "bereavement":
		return "Bereavement"
	case "other":
		return "Other"
	default:
		if len(t) > 0 {
			return strings.ToUpper(t[:1]) + strings.ToLower(t[1:])
		}
		return t
	}
}
