package infrastructure_test

import (
	"context"
	"fmt"
	"os"
	"path/filepath"
	"strings"
	"testing"
	"time"

	"github.com/voxire/onion/internal/testutil"
)

// The migration runs on entries as production has them and leaves them as they
// were. Running it again changes nothing.
func TestReviewVersionMigrationKeepsExistingEntries(t *testing.T) {
	db := testutil.OpenDB(t)
	ctx := context.Background()
	conn, err := db.Conn(ctx)
	if err != nil {
		t.Fatal(err)
	}
	defer func() { _ = conn.Close() }()
	table := fmt.Sprintf("zz_pcm_%d", time.Now().UnixNano())
	t.Cleanup(func() { _, _ = db.Exec("DROP TABLE IF EXISTS " + table) })
	exec := func(stmt string) {
		t.Helper()
		if _, err := conn.ExecContext(ctx, stmt); err != nil {
			t.Fatalf("%s: %v", stmt, err)
		}
	}
	exec("CREATE TABLE " + table + " (id BIGINT NOT NULL AUTO_INCREMENT PRIMARY KEY, amount DECIMAL(18,3) NOT NULL, review_status VARCHAR(20) NOT NULL)")
	exec("INSERT INTO " + table + " (amount, review_status) VALUES (1000000, 'pending'), (5.125, 'none')")

	raw, err := os.ReadFile(filepath.Join("..", "..", "sql", "migration_20261217_register_entry_review_version.sql"))
	if err != nil {
		t.Fatal(err)
	}
	var lines []string
	for _, line := range strings.Split(strings.ReplaceAll(string(raw), "pos_cash_movements", table), "\n") {
		if !strings.HasPrefix(strings.TrimSpace(line), "--") {
			lines = append(lines, line)
		}
	}
	for range 2 {
		for _, stmt := range strings.Split(strings.Join(lines, "\n"), ";") {
			if strings.TrimSpace(stmt) != "" {
				exec(stmt)
			}
		}
	}
	var got string
	if err := conn.QueryRowContext(ctx, "SELECT GROUP_CONCAT(CONCAT_WS('|', amount, review_status, review_version) ORDER BY id SEPARATOR ' ') FROM "+table).Scan(&got); err != nil {
		t.Fatal(err)
	}
	if want := "1000000.000|pending|0 5.125|none|0"; got != want {
		t.Fatalf("after the migration\n got %s\nwant %s", got, want)
	}
}
