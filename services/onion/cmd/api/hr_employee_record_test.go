package main

import (
	"fmt"
	"net/http"
	"strconv"
	"testing"
)

// TestEmployeeRecordByRole reads and saves the same employee records with the
// real system roles.
func TestEmployeeRecordByRole(t *testing.T) {
	h := newHRRoutes(t)
	owner := h.business(hrRolesBusiness)
	otherOwner := h.business(hrRolesOtherBusiness)

	// seed writes one complete record, linked to userID when there is one.
	seed := func(businessID, userID int64, firstName string) int64 {
		t.Helper()
		var link any
		if userID > 0 {
			link = userID
		}
		email := fmt.Sprintf("%s.%d@example.test", firstName, businessID)
		h.exec(`INSERT INTO hr_employees
			(owner_id, business_id, user_id, first_name, last_name, email, employment_type, status, salary, hourly_rate, overtime_rate,
			 address, emergency_contact_name, emergency_contact_phone, notes)
			VALUES (?, ?, ?, ?, 'Record', ?, 'full_time', 'active', '1200.50', '8.25', '12.00', '12 Cedar St', 'Sam', '+96170000001', 'Written by HR')`,
			businessID, businessID, link, firstName, email)
		var id int64
		if err := h.db.QueryRow(`SELECT id FROM hr_employees WHERE business_id = ? AND email = ?`, businessID, email).Scan(&id); err != nil {
			t.Fatalf("read seeded employee: %v", err)
		}
		return id
	}
	stored := func(id int64) string {
		t.Helper()
		var values string
		if err := h.db.QueryRow(`SELECT CONCAT_WS('|', COALESCE(salary,''), COALESCE(hourly_rate,''), COALESCE(overtime_rate,''),
			COALESCE(address,''), COALESCE(emergency_contact_name,''), COALESCE(emergency_contact_phone,''), COALESCE(notes,''))
			FROM hr_employees WHERE id = ?`, id).Scan(&values); err != nil {
			t.Fatalf("read stored employee: %v", err)
		}
		return values
	}
	const complete = "1200.50|8.25|12.00|12 Cedar St|Sam|+96170000001|Written by HR"

	colleague := seed(hrRolesBusiness, 0, "Alex")
	foreign := seed(hrRolesOtherBusiness, 0, "Robin")

	has := func(record map[string]any, key string) bool {
		value, ok := record[key]
		return ok && value != "" && value != nil && value != float64(0)
	}
	check := func(t *testing.T, what string, record map[string]any, contact, notes, pay bool) {
		t.Helper()
		if record["first_name"] == nil {
			t.Fatalf("%s: no employee in the answer: %v", what, record)
		}
		for _, key := range []string{"address", "emergency_contact_name", "emergency_contact_phone"} {
			if has(record, key) != contact {
				t.Errorf("%s: %s present = %v, want %v", what, key, !contact, contact)
			}
		}
		if has(record, "notes") != notes {
			t.Errorf("%s: notes present = %v, want %v", what, !notes, notes)
		}
		if has(record, "salary") != pay {
			t.Errorf("%s: salary present = %v, want %v", what, !pay, pay)
		}
	}
	employee := func(body map[string]any) map[string]any {
		record, _ := body["employee"].(map[string]any)
		return record
	}

	// saveBody turns what a read returned into a save. Answers carry 64-bit ids
	// as text, a save takes them as numbers.
	saveBody := func(record map[string]any) map[string]any {
		out := map[string]any{}
		for _, key := range []string{
			"first_name", "last_name", "email", "phone", "employment_type", "status",
			"salary", "hourly_rate", "overtime_rate", "address", "emergency_contact_name", "emergency_contact_phone", "notes",
		} {
			if value, ok := record[key]; ok {
				out[key] = value
			}
		}
		if text, ok := record["user_id"].(string); ok {
			id, err := strconv.ParseInt(text, 10, 64)
			if err != nil {
				t.Fatalf("user_id %q: %v", text, err)
			}
			out["user_id"] = id
		}
		return out
	}

	for _, tc := range []struct {
		name                 string
		person               hrPerson
		reads, manages, pays bool
	}{
		{"owner", owner, true, true, true},
		{"HR admin", h.member(hrRolesBusiness, "hr.admin"), true, true, true},
		{"HR manager", h.member(hrRolesBusiness, "hr.manager"), true, true, false},
		{"HR employee", h.member(hrRolesBusiness, "hr.employee"), true, false, false},
		{"HR viewer", h.member(hrRolesBusiness, "hr.viewer"), true, false, false},
		{"member without HR", h.member(hrRolesBusiness, ""), false, false, false},
	} {
		t.Run(tc.name, func(t *testing.T) {
			path := fmt.Sprintf("/hr/employees/%d", colleague)
			status, body := h.call(tc.person, http.MethodGet, path, nil)
			if !tc.reads {
				if status != http.StatusForbidden {
					t.Fatalf("read = %d %v, want 403", status, body)
				}
				return
			}
			if status != http.StatusOK {
				t.Fatalf("read = %d %v, want 200", status, body)
			}
			check(t, "colleague", employee(body), tc.manages, tc.manages, tc.pays)

			own := seed(hrRolesBusiness, tc.person.userID, fmt.Sprintf("Own%d", tc.person.userID))
			status, body = h.call(tc.person, http.MethodGet, "/hr/employees?limit=100", nil)
			rows, _ := body["employees"].([]any)
			if status != http.StatusOK || len(rows) < 2 {
				t.Fatalf("list = %d %v, want the colleague and the own record", status, body)
			}
			for _, row := range rows {
				record, _ := row.(map[string]any)
				mine := fmt.Sprint(record["id"]) == fmt.Sprint(own)
				check(t, fmt.Sprintf("list, own row %v", mine), record, tc.manages || mine, tc.manages && !mine, tc.pays)
			}

			status, body = h.call(tc.person, http.MethodGet, "/hr/employees/me", nil)
			if status != http.StatusOK {
				t.Fatalf("own record = %d %v, want 200", status, body)
			}
			check(t, "own record", employee(body), true, false, tc.pays)

			// A save sends back what the answer carried. Whatever the answer
			// left out must still be there afterwards.
			for what, id := range map[string]int64{"colleague": colleague, "own record": own} {
				target := fmt.Sprintf("/hr/employees/%d", id)
				_, read := h.call(tc.person, http.MethodGet, target, nil)
				record := saveBody(employee(read))
				record["phone"] = "+96170000099"
				status, body = h.call(tc.person, http.MethodPut, target, record)
				if !tc.manages {
					if status != http.StatusForbidden {
						t.Errorf("%s: save = %d %v, want 403", what, status, body)
					}
				} else if status != http.StatusOK {
					t.Errorf("%s: save = %d %v, want 200", what, status, body)
				} else {
					check(t, what+" after a save", employee(body), true, what == "colleague", tc.pays)
				}
				if got := stored(id); got != complete {
					t.Errorf("%s: stored after the save = %q, want %q", what, got, complete)
				}
			}

			status, body = h.call(tc.person, http.MethodGet, fmt.Sprintf("/hr/employees/%d", foreign), nil)
			if status != http.StatusNotFound {
				t.Errorf("record of another business = %d %v, want 404", status, body)
			}
		})
	}

	t.Run("a manager can still change and clear what they see", func(t *testing.T) {
		manager := h.member(hrRolesBusiness, "hr.manager")
		target := fmt.Sprintf("/hr/employees/%d", colleague)
		_, read := h.call(manager, http.MethodGet, target, nil)
		record := saveBody(employee(read))
		record["address"] = ""
		record["notes"] = "Changed"
		if status, body := h.call(manager, http.MethodPut, target, record); status != http.StatusOK {
			t.Fatalf("save = %d %v, want 200", status, body)
		}
		if got, want := stored(colleague), "1200.50|8.25|12.00||Sam|+96170000001|Changed"; got != want {
			t.Errorf("stored = %q, want %q", got, want)
		}
	})

	t.Run("the other business reads its own record only", func(t *testing.T) {
		status, body := h.call(otherOwner, http.MethodGet, fmt.Sprintf("/hr/employees/%d", foreign), nil)
		if status != http.StatusOK {
			t.Fatalf("read = %d %v, want 200", status, body)
		}
		check(t, "own business", employee(body), true, true, true)
		if status, body = h.call(otherOwner, http.MethodGet, fmt.Sprintf("/hr/employees/%d", colleague), nil); status != http.StatusNotFound {
			t.Errorf("foreign record = %d %v, want 404", status, body)
		}
	})
}
