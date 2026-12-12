package application

import (
	"context"
	"errors"
	"reflect"
	"strings"
	"testing"
)

// deleteUserLog records the order of every call DeleteUser makes into the
// repository and the erasers.
type deleteUserLog struct{ calls []string }

// deleteUserRepo implements the repository calls DeleteUser makes; any other
// call panics on the nil embedded interface, which fails the test.
type deleteUserRepo struct {
	repository
	log      *deleteUserLog
	checkErr error
}

func (r *deleteUserRepo) GetUserByID(_ context.Context, id int64) (*UserRow, error) {
	return &UserRow{ID: id}, nil
}

func (r *deleteUserRepo) CheckUserDeletable(context.Context, int64) error {
	r.log.calls = append(r.log.calls, "check")
	return r.checkErr
}

func (r *deleteUserRepo) DeleteUser(context.Context, int64) (*DeletedUser, error) {
	r.log.calls = append(r.log.calls, "delete")
	return &DeletedUser{}, nil
}

type fakeEraser struct {
	name string
	log  *deleteUserLog
	err  error
}

func (e *fakeEraser) EraseUserData(context.Context, int64) error {
	e.log.calls = append(e.log.calls, "erase "+e.name)
	return e.err
}

func newDeleteUserService(log *deleteUserLog, checkErr error, failing string, failure error) *Service {
	var erasers []NamedUserDataEraser
	for _, name := range []string{"pos", "flow", "caret"} {
		eraser := &fakeEraser{name: name, log: log}
		if name == failing {
			eraser.err = failure
		}
		erasers = append(erasers, NamedUserDataEraser{Name: name, Eraser: eraser})
	}
	return (&Service{repo: &deleteUserRepo{log: log, checkErr: checkErr}}).WithUserDataErasers(erasers...)
}

func TestDeleteUserErasesModuleDataBeforeDeletingTheUser(t *testing.T) {
	log := &deleteUserLog{}
	if _, err := newDeleteUserService(log, nil, "", nil).DeleteUser(context.Background(), 0, 42); err != nil {
		t.Fatalf("DeleteUser: %v", err)
	}
	want := []string{"check", "erase pos", "erase flow", "erase caret", "delete"}
	if !reflect.DeepEqual(log.calls, want) {
		t.Errorf("calls = %v, want %v", log.calls, want)
	}
}

func TestDeleteUserStopsBeforeDeletingWhenAnEraserFails(t *testing.T) {
	log := &deleteUserLog{}
	failure := errors.New("database is gone")
	_, err := newDeleteUserService(log, nil, "flow", failure).DeleteUser(context.Background(), 0, 42)
	if !errors.Is(err, failure) {
		t.Fatalf("DeleteUser error = %v, want it to wrap %v", err, failure)
	}
	if !strings.HasPrefix(err.Error(), "flow: ") {
		t.Errorf("error %q does not name the failing module", err)
	}
	want := []string{"check", "erase pos", "erase flow"}
	if !reflect.DeepEqual(log.calls, want) {
		t.Errorf("calls = %v, want %v: the user row must stay so a retry can finish", log.calls, want)
	}
}

func TestDeleteUserRunsNoEraserWhenTheUserCannotBeDeleted(t *testing.T) {
	log := &deleteUserLog{}
	_, err := newDeleteUserService(log, ErrUserHasBilledPlan, "", nil).DeleteUser(context.Background(), 0, 42)
	if !errors.Is(err, ErrUserHasBilledPlan) {
		t.Fatalf("DeleteUser error = %v, want ErrUserHasBilledPlan", err)
	}
	if want := []string{"check"}; !reflect.DeepEqual(log.calls, want) {
		t.Errorf("calls = %v, want %v", log.calls, want)
	}
}
