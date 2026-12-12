package main

import (
	"context"
	"database/sql"
	"reflect"
	"testing"

	platformConfig "github.com/voxire/onion/internal/platform/config"
	"github.com/voxire/onion/internal/platform/database/dbclient"
)

// Deleting a user from the console only erases the data of modules wired
// here. A module dropped from the wiring keeps a deleted person's rows, so
// the production list is pinned: changing it must change this test too.
func TestConsoleUserDeletionErasesEveryModule(t *testing.T) {
	// An unconnected handle: modules keep it, nothing here queries it.
	db, err := sql.Open("mysql", "test:test@tcp(127.0.0.1:1)/none")
	if err != nil {
		t.Fatal(err)
	}
	t.Cleanup(func() { _ = db.Close() })
	dbclient.UseForTesting(db)
	previous := platformConfig.GlobalConfig
	platformConfig.GlobalConfig = &platformConfig.AppConfig{}
	t.Cleanup(func() { platformConfig.GlobalConfig = previous })

	modules := initializeModules(context.Background())
	// Each name is pinned to its module's type, so wiring one module under
	// another's name fails here too.
	want := []string{
		"pos member locations: *memberlocations.Module",
		"pos users: *users.Module",
		"flow: *workspaces.Module",
		"hr employees: *hr_core.Module",
		"hr staff: *staff.Module",
		"notifications: *notifications.Module",
		"caret: *memory.Module",
	}
	var got []string
	for _, eraser := range modules.Console.UserDataErasers() {
		got = append(got, eraser.Name+": "+reflect.TypeOf(eraser.Eraser).String())
	}
	if !reflect.DeepEqual(got, want) {
		t.Errorf("console user erasers = %q, want %q", got, want)
	}
}
