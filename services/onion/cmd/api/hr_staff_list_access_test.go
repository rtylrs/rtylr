package main

import (
	stdhttp "net/http"
	"testing"
)

const (
	hrStaffListPath = "/hr/staff/v1/staff"
	hrDirectoryPath = "/hr/staff/v1/staff/directory?page=1&page_size=1"
)

func (h *hrRoutes) staffMember(businessID int64, firstName string) {
	h.t.Helper()
	h.exec(`INSERT INTO hr_staff (owner_id, business_id, first_name, last_name, email, role, status, salary, address, start_date, apps)
		VALUES (?, ?, ?, 'Staff', ?, 'Barista', 'active', 1234.00, 'Home street 1', '2026-01-01', '[]')`,
		businessID, businessID, firstName, firstName+"@example.test")
}

func (h *hrRoutes) setDirectory(businessID int64, on bool) {
	h.t.Helper()
	h.exec(`INSERT INTO hr_company_config (owner_id, business_id, directory_enabled) VALUES (?, ?, ?)
		ON DUPLICATE KEY UPDATE directory_enabled = VALUES(directory_enabled)`, businessID, businessID, on)
}

// The staff list is what HR plans shifts with, so whoever manages employees
// reads it while the company directory is off. Everybody else, and the
// directory itself, stays behind the switch.
func TestStaffListAccessByRoleAndDirectorySwitch(t *testing.T) {
	for _, directory := range []struct {
		name  string
		saved bool
		on    bool
	}{
		{name: "new business, never set"},
		{name: "off", saved: true},
		{name: "on", saved: true, on: true},
	} {
		t.Run(directory.name, func(t *testing.T) {
			h := newHRRoutes(t)
			owner := h.business(hrRolesBusiness)
			otherOwner := h.business(hrRolesOtherBusiness)
			h.staffMember(hrRolesBusiness, "Alex")
			h.staffMember(hrRolesOtherBusiness, "Robin")
			if directory.saved {
				h.setDirectory(hrRolesBusiness, directory.on)
			}

			type want struct {
				list      string
				directory string
				pay       bool
			}
			off := "directory_disabled"
			manages := want{directory: off}
			reads := want{list: off, directory: off}
			if directory.on {
				manages, reads = want{}, want{}
			}
			managesPay := manages
			managesPay.pay = true

			for _, person := range []struct {
				name string
				as   hrPerson
				want want
			}{
				{"owner", owner, managesPay},
				{"HR admin", h.member(hrRolesBusiness, "hr.admin"), managesPay},
				{"HR manager", h.member(hrRolesBusiness, "hr.manager"), manages},
				{"HR employee", h.member(hrRolesBusiness, "hr.employee"), reads},
				{"HR viewer", h.member(hrRolesBusiness, "hr.viewer"), reads},
			} {
				t.Run(person.name, func(t *testing.T) {
					h.t = t
					status, body := h.call(person.as, stdhttp.MethodGet, hrStaffListPath, nil)
					if person.want.list != "" {
						if status != stdhttp.StatusForbidden || body["code"] != person.want.list || body["staff"] != nil {
							t.Fatalf("staff list = %d %v, want 403 %s", status, body, person.want.list)
						}
					} else {
						staff, _ := body["staff"].([]any)
						if status != stdhttp.StatusOK || len(staff) != 1 {
							t.Fatalf("staff list = %d %v, want only Alex", status, body)
						}
						row, _ := staff[0].(map[string]any)
						if row["first_name"] != "Alex" {
							t.Fatalf("listed %v, want Alex of this business", row["first_name"])
						}
						if _, pay := row["salary"]; pay != person.want.pay {
							t.Fatalf("pay shown = %v, want %v: %v", pay, person.want.pay, row)
						}
						if _, home := row["address"]; home != person.want.pay {
							t.Fatalf("home address shown = %v, want %v: %v", home, person.want.pay, row)
						}
					}

					status, body = h.call(person.as, stdhttp.MethodGet, hrDirectoryPath, nil)
					if person.want.directory != "" {
						if status != stdhttp.StatusForbidden || body["code"] != person.want.directory {
							t.Fatalf("directory = %d %v, want 403 %s", status, body, person.want.directory)
						}
					} else if status != stdhttp.StatusOK {
						t.Fatalf("directory = %d %v, want 200", status, body)
					}
				})
			}

			t.Run("member without HR", func(t *testing.T) {
				h.t = t
				for _, role := range []string{"", "flow.contributor"} {
					status, body := h.call(h.member(hrRolesBusiness, role), stdhttp.MethodGet, hrStaffListPath, nil)
					// The Directory page of Work reads this list for members of Work.
					if status == stdhttp.StatusOK && !directory.on {
						t.Fatalf("%q read the staff list: %v", role, body)
					}
				}
			})

			t.Run("other business", func(t *testing.T) {
				h.t = t
				status, body := h.call(otherOwner, stdhttp.MethodGet, hrStaffListPath, nil)
				staff, _ := body["staff"].([]any)
				var first map[string]any
				if len(staff) == 1 {
					first, _ = staff[0].(map[string]any)
				}
				if status != stdhttp.StatusOK || first["first_name"] != "Robin" {
					t.Fatalf("other owner's list = %d %v, want only Robin", status, body)
				}
				crossed := otherOwner
				crossed.businessID = hrRolesBusiness
				if status, body := h.call(crossed, stdhttp.MethodGet, hrStaffListPath, nil); status == stdhttp.StatusOK {
					t.Fatalf("an owner read another business's staff: %v", body)
				}
			})
		})
	}
}
