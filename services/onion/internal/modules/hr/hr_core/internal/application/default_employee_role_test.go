package application

import (
	"context"
	"errors"
	"reflect"
	"testing"
	"time"

	"github.com/voxire/onion/internal/modules/hr/hr_core/internal/domain"
)

type roleAssignment struct {
	BusinessID int64
	EmployeeID int64
}

// fakeProvisioningRepo stands in for the repository on the paths that create
// an employee, so the default role assignment can be exercised without a
// database. A method these paths should not reach panics through the nil
// embedded interface.
type fakeProvisioningRepo struct {
	repository
	employeeID    int64
	employeeIDErr error
	ensureErr     error
	assignErr     error
	calls         []string
	assigned      []roleAssignment
}

func (f *fakeProvisioningRepo) EnsureEmployeeForUser(_ context.Context, _, _ int64, _, _, _ string) error {
	f.calls = append(f.calls, "ensure")
	return f.ensureErr
}

func (f *fakeProvisioningRepo) GetEmployeeIDByUserID(_ context.Context, _, _ int64) (int64, error) {
	f.calls = append(f.calls, "lookup")
	if f.employeeIDErr != nil {
		return 0, f.employeeIDErr
	}
	return f.employeeID, nil
}

func (f *fakeProvisioningRepo) AssignDefaultEmployeeRole(_ context.Context, businessID, employeeID int64) error {
	f.calls = append(f.calls, "assign")
	if f.assignErr != nil {
		return f.assignErr
	}
	f.assigned = append(f.assigned, roleAssignment{BusinessID: businessID, EmployeeID: employeeID})
	return nil
}

func (f *fakeProvisioningRepo) CreateEmployee(_ context.Context, _ int64, emp domain.EmployeeRecord) (*domain.EmployeeRecord, error) {
	f.calls = append(f.calls, "create")
	emp.ID = f.employeeID
	return &emp, nil
}

func (f *fakeProvisioningRepo) CreateInviteToken(_ context.Context, _, _ int64, _ time.Time) (string, error) {
	f.calls = append(f.calls, "token")
	return "invite-token", nil
}

const testProvisionedUserID = int64(9101)

func ensureTestMember(repo *fakeProvisioningRepo) error {
	svc := &Service{repo: repo}
	return svc.EnsureEmployeeForUser(context.Background(), testOwnerID, testProvisionedUserID, "Ada", "Lovelace", "ada@example.test")
}

// The regression behind the staff directory refusal: a member provisioned from
// a business membership was left without any HR role.
func TestEnsureEmployeeForUser_AssignsTheDefaultRoleToTheProvisionedEmployee(t *testing.T) {
	repo := &fakeProvisioningRepo{employeeID: 4101}

	if err := ensureTestMember(repo); err != nil {
		t.Fatalf("EnsureEmployeeForUser: %v", err)
	}

	if want := []string{"ensure", "lookup", "assign"}; !reflect.DeepEqual(repo.calls, want) {
		t.Errorf("calls = %v, want %v", repo.calls, want)
	}
	if want := []roleAssignment{{BusinessID: testOwnerID, EmployeeID: 4101}}; !reflect.DeepEqual(repo.assigned, want) {
		t.Errorf("assigned = %+v, want %+v", repo.assigned, want)
	}
}

func TestEnsureEmployeeForUser_AssignsNoRoleWhenTheEmployeeWasNotCreated(t *testing.T) {
	ensureErr := errors.New("db down")
	repo := &fakeProvisioningRepo{employeeID: 4101, ensureErr: ensureErr}

	if err := ensureTestMember(repo); !errors.Is(err, ensureErr) {
		t.Fatalf("err = %v, want %v", err, ensureErr)
	}
	if len(repo.assigned) != 0 {
		t.Errorf("assigned = %+v, want none", repo.assigned)
	}
}

// A user already employed by another business gets no employee row here, so
// there is nothing to give a role to and nothing to report.
func TestEnsureEmployeeForUser_UserWithoutAnEmployeeRowHereIsNotAnError(t *testing.T) {
	repo := &fakeProvisioningRepo{employeeIDErr: domain.ErrEmployeeNotFound}

	if err := ensureTestMember(repo); err != nil {
		t.Fatalf("EnsureEmployeeForUser: %v", err)
	}
	if len(repo.assigned) != 0 {
		t.Errorf("assigned = %+v, want none", repo.assigned)
	}
}

func TestEnsureEmployeeForUser_ReportsAFailedEmployeeLookup(t *testing.T) {
	lookupErr := errors.New("db down")
	repo := &fakeProvisioningRepo{employeeIDErr: lookupErr}

	if err := ensureTestMember(repo); !errors.Is(err, lookupErr) {
		t.Fatalf("err = %v, want %v", err, lookupErr)
	}
	if len(repo.assigned) != 0 {
		t.Errorf("assigned = %+v, want none", repo.assigned)
	}
}

// A member left without a role is the original bug, so a failed assignment
// must reach the caller instead of passing as a finished provisioning.
func TestEnsureEmployeeForUser_ReportsAFailedRoleAssignment(t *testing.T) {
	assignErr := errors.New("db down")
	repo := &fakeProvisioningRepo{employeeID: 4101, assignErr: assignErr}

	if err := ensureTestMember(repo); !errors.Is(err, assignErr) {
		t.Fatalf("err = %v, want %v", err, assignErr)
	}
}

func TestInviteEmployee_AssignsTheDefaultRoleBeforeIssuingTheToken(t *testing.T) {
	repo := &fakeProvisioningRepo{employeeID: 4102}

	token, err := (&Service{repo: repo}).InviteEmployee(context.Background(), testOwnerID, domain.EmployeeRecord{
		FirstName: "Grace", LastName: "Hopper", Email: "grace@example.test",
	})
	if err != nil {
		t.Fatalf("InviteEmployee: %v", err)
	}

	if token != "invite-token" {
		t.Errorf("token = %q, want the issued invite token", token)
	}
	if want := []string{"create", "assign", "token"}; !reflect.DeepEqual(repo.calls, want) {
		t.Errorf("calls = %v, want %v", repo.calls, want)
	}
	if want := []roleAssignment{{BusinessID: testOwnerID, EmployeeID: 4102}}; !reflect.DeepEqual(repo.assigned, want) {
		t.Errorf("assigned = %+v, want %+v", repo.assigned, want)
	}
}

func TestInviteEmployee_IssuesNoTokenWhenTheRoleAssignmentFails(t *testing.T) {
	assignErr := errors.New("db down")
	repo := &fakeProvisioningRepo{employeeID: 4102, assignErr: assignErr}

	_, err := (&Service{repo: repo}).InviteEmployee(context.Background(), testOwnerID, domain.EmployeeRecord{
		FirstName: "Grace", LastName: "Hopper", Email: "grace@example.test",
	})
	if !errors.Is(err, assignErr) {
		t.Fatalf("err = %v, want %v", err, assignErr)
	}
	if want := []string{"create", "assign"}; !reflect.DeepEqual(repo.calls, want) {
		t.Errorf("calls = %v, want %v", repo.calls, want)
	}
}
