package application_test

import (
	"context"
	"database/sql"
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

	runPOSRegisterFlagMigration(t, db)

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

// An admin may already have added a rule or a per-user target for the flag.
// Turning the master switch on would activate those for businesses beyond the
// two test ones, so the migration then leaves the switch off.
func TestPOSRegisterFlag_LeavesTheSwitchOffWhenOtherRulesOrTargetsExist(t *testing.T) {
	db := testutil.OpenDB(t)
	ctx := context.Background()
	exec := func(query string, args ...any) {
		t.Helper()
		if _, err := db.ExecContext(ctx, query, args...); err != nil {
			t.Fatalf("%s: %v", query, err)
		}
	}
	switchState := func() bool {
		t.Helper()
		var on bool
		if err := db.QueryRowContext(ctx, `SELECT enabled FROM feature_flags WHERE feature_key = 'app.pos.register'`).Scan(&on); err != nil {
			t.Fatalf("read switch: %v", err)
		}
		return on
	}
	t.Cleanup(func() {
		bg := context.Background()
		_, _ = db.ExecContext(bg, `DELETE FROM feature_rules WHERE feature_key = 'app.pos.register' AND description = 'admin rule'`)
		_, _ = db.ExecContext(bg, `DELETE FROM feature_targets WHERE feature_key = 'app.pos.register'`)
		_, _ = db.ExecContext(bg, `UPDATE feature_flags SET enabled = TRUE WHERE feature_key = 'app.pos.register'`)
	})

	exec(`UPDATE feature_flags SET enabled = FALSE WHERE feature_key = 'app.pos.register'`)
	exec(`INSERT INTO feature_rules (feature_key, priority, description, variant, rollout_percentage, enabled)
		VALUES ('app.pos.register', 1, 'admin rule', 'true', 100, TRUE)`)
	runPOSRegisterFlagMigration(t, db)
	if switchState() {
		t.Fatal("another rule exists, yet the migration turned the switch on")
	}

	exec(`DELETE FROM feature_rules WHERE feature_key = 'app.pos.register' AND description = 'admin rule'`)
	exec(`INSERT INTO feature_targets (feature_key, owner_id, enabled) VALUES ('app.pos.register', 424242, TRUE)`)
	runPOSRegisterFlagMigration(t, db)
	if switchState() {
		t.Fatal("a per-user target exists, yet the migration turned the switch on")
	}

	exec(`DELETE FROM feature_targets WHERE feature_key = 'app.pos.register'`)
	runPOSRegisterFlagMigration(t, db)
	if !switchState() {
		t.Fatal("with only its own rule, the migration left the switch off")
	}
}

// runPOSRegisterFlagMigration runs the migration file on one connection, so its
// transaction spans every statement as it does under migrate.sh.
func runPOSRegisterFlagMigration(t *testing.T, db *sql.DB) {
	t.Helper()
	ctx := context.Background()
	script, err := os.ReadFile(posRegisterFlagMigration)
	if err != nil {
		t.Fatalf("read migration: %v", err)
	}
	conn, err := db.Conn(ctx)
	if err != nil {
		t.Fatalf("conn: %v", err)
	}
	defer conn.Close()
	for _, stmt := range migrationStatements(string(script)) {
		if _, err := conn.ExecContext(ctx, stmt); err != nil {
			t.Fatalf("run migration: %v", err)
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
