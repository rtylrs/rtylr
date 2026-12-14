package infrastructure_test

import (
	"context"
	"database/sql"
	"fmt"
	"os"
	"strings"
	"testing"
	"time"

	"github.com/voxire/onion/internal/testutil"
)

const currencyMigration = "../../sql/migration_20261214_location_currency_default.sql"

// The test database is built from the current schema, where the column default
// is already NULL, so there the migration only ever takes its no-op branch. This
// test gives it the table shape it was written for: a scratch database whose
// pos_locations still defaults to 'USD'.
func TestLocationCurrencyMigration_ClearsTheOldUSDDefaultOnce(t *testing.T) {
	db := testutil.OpenDB(t)
	ctx := context.Background()

	script, err := os.ReadFile(currencyMigration)
	if err != nil {
		t.Fatalf("read migration: %v", err)
	}

	conn, err := db.Conn(ctx)
	if err != nil {
		t.Fatalf("conn: %v", err)
	}
	var home string
	if err := conn.QueryRowContext(ctx, "SELECT DATABASE()").Scan(&home); err != nil {
		t.Fatalf("current database: %v", err)
	}
	scratch := fmt.Sprintf("onion_locfix_%d", time.Now().UnixNano())
	exec := func(query string) {
		t.Helper()
		if _, err := conn.ExecContext(ctx, query); err != nil {
			t.Fatalf("%s: %v", query, err)
		}
	}
	exec("CREATE DATABASE " + scratch)
	t.Cleanup(func() {
		// Point the connection home before it goes back to the pool, so no
		// later test runs against the dropped scratch database.
		_, _ = conn.ExecContext(context.Background(), "USE "+home)
		_ = conn.Close()
		_, _ = db.ExecContext(context.Background(), "DROP DATABASE IF EXISTS "+scratch)
	})
	exec("USE " + scratch)
	exec(`CREATE TABLE pos_locations (
		id BIGINT AUTO_INCREMENT PRIMARY KEY,
		business_id BIGINT NOT NULL,
		name VARCHAR(100) NOT NULL,
		currency VARCHAR(10) DEFAULT 'USD'
	)`)
	exec(`INSERT INTO pos_locations (business_id, name) VALUES (1, 'defaulted')`)
	exec(`INSERT INTO pos_locations (business_id, name, currency) VALUES (1, 'lbp', 'LBP')`)
	// Written before the fix, a 'USD' looks exactly like the default, so it is
	// cleared too. No API ever wrote this column, so only a hand edit could
	// have put it there.
	exec(`INSERT INTO pos_locations (business_id, name, currency) VALUES (1, 'explicit usd', 'USD')`)

	run := func() {
		t.Helper()
		for _, stmt := range sqlStatements(string(script)) {
			exec(stmt)
		}
	}
	currencies := func() map[string]string {
		t.Helper()
		rows, err := conn.QueryContext(ctx, `SELECT name, COALESCE(currency, 'NULL') FROM pos_locations`)
		if err != nil {
			t.Fatalf("read locations: %v", err)
		}
		defer rows.Close()
		got := map[string]string{}
		for rows.Next() {
			var name, currency string
			if err := rows.Scan(&name, &currency); err != nil {
				t.Fatalf("scan: %v", err)
			}
			got[name] = currency
		}
		if err := rows.Err(); err != nil {
			t.Fatalf("rows: %v", err)
		}
		return got
	}
	columnDefault := func() string {
		t.Helper()
		var def sql.NullString
		err := conn.QueryRowContext(ctx, `SELECT COLUMN_DEFAULT FROM INFORMATION_SCHEMA.COLUMNS
			WHERE TABLE_SCHEMA = ? AND TABLE_NAME = 'pos_locations' AND COLUMN_NAME = 'currency'`, scratch).Scan(&def)
		if err != nil {
			t.Fatalf("column default: %v", err)
		}
		if !def.Valid {
			return "NULL"
		}
		return def.String
	}
	expect := func(when string, want map[string]string) {
		t.Helper()
		got := currencies()
		for name, currency := range want {
			if got[name] != currency {
				t.Errorf("%s: %q currency = %s, want %s", when, name, got[name], currency)
			}
		}
		if d := columnDefault(); d != "NULL" {
			t.Errorf("%s: column default = %s, want NULL", when, d)
		}
	}

	run()
	expect("first run", map[string]string{"defaulted": "NULL", "lbp": "LBP", "explicit usd": "NULL"})

	run()
	expect("second run", map[string]string{"defaulted": "NULL", "lbp": "LBP", "explicit usd": "NULL"})

	// Once the default is gone, a USD chosen on purpose is never cleared again.
	exec(`UPDATE pos_locations SET currency = 'USD' WHERE name = 'defaulted'`)
	run()
	expect("run after a deliberate USD", map[string]string{"defaulted": "USD", "lbp": "LBP"})
}

// sqlStatements splits a migration file into statements: it drops comment
// lines and splits on semicolons, which this file uses only as terminators.
func sqlStatements(script string) []string {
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
