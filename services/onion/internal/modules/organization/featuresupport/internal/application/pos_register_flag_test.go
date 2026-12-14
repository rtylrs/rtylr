package application_test

import (
	"context"
	"os"
	"strings"
	"testing"

	"github.com/voxire/onion/internal/modules/organization/featuresupport/internal/application"
	"github.com/voxire/onion/internal/modules/organization/featuresupport/internal/infrastructure"
	"github.com/voxire/onion/internal/testutil"
)

const posRegisterFlagMigration = "../../sql/migration_20261215_pos_register_test_businesses.sql"

// The POS Register flag is on for its two test businesses, Voxire (1) and Two
// Shots Coffee (10), and off for every other business. The test database is
// migrated already; running the file again here also proves a re-run adds no
// second rule or condition.
func TestPOSRegisterFlag_OnOnlyForTheTestBusinesses(t *testing.T) {
	db := testutil.OpenDB(t)
	ctx := context.Background()

	script, err := os.ReadFile(posRegisterFlagMigration)
	if err != nil {
		t.Fatalf("read migration: %v", err)
	}
	for _, stmt := range migrationStatements(string(script)) {
		if _, err := db.ExecContext(ctx, stmt); err != nil {
			t.Fatalf("re-run migration: %v", err)
		}
	}

	var rules, conditions int
	if err := db.QueryRowContext(ctx, `SELECT COUNT(*) FROM feature_rules WHERE feature_key = 'app.pos.register'`).Scan(&rules); err != nil {
		t.Fatalf("count rules: %v", err)
	}
	if err := db.QueryRowContext(ctx, `SELECT COUNT(*) FROM feature_rule_conditions c
		JOIN feature_rules r ON r.id = c.rule_id WHERE r.feature_key = 'app.pos.register'`).Scan(&conditions); err != nil {
		t.Fatalf("count conditions: %v", err)
	}
	if rules != 1 || conditions != 1 {
		t.Fatalf("after a re-run: %d rules and %d conditions, want 1 and 1", rules, conditions)
	}

	svc := application.NewService(ctx, infrastructure.NewRepository(db))
	for _, tc := range []struct {
		business int64
		want     bool
	}{
		{1, true},
		{10, true},
		{2, false},
		{100, false},
		{1001, false},
	} {
		if got := svc.IsEnabledFor(ctx, "app.pos.register", tc.business, 0, false); got != tc.want {
			t.Errorf("business %d: app.pos.register = %v, want %v", tc.business, got, tc.want)
		}
	}
}

// migrationStatements drops comment lines and splits on semicolons, which this
// file uses only as terminators.
func migrationStatements(script string) []string {
	var body strings.Builder
	for _, line := range strings.Split(script, "\n") {
		if strings.HasPrefix(strings.TrimSpace(line), "--") {
			continue
		}
		body.WriteString(line)
		body.WriteString("\n")
	}
	var out []string
	for _, stmt := range strings.Split(body.String(), ";") {
		if s := strings.TrimSpace(stmt); s != "" {
			out = append(out, s)
		}
	}
	return out
}
