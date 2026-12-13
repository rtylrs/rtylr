package audit

import (
	"io/fs"
	"os"
	"path/filepath"
	"regexp"
	"strings"
	"testing"
)

// writesToHistory matches SQL that would change or remove a History line.
// The table may be backticked and schema qualified.
var writesToHistory = regexp.MustCompile("(?is)\\b(update(\\s+(low_priority|ignore))*|delete(\\s+(low_priority|quick|ignore))*\\s+from|truncate(\\s+table)?|replace(\\s+into)?|drop\\s+table(\\s+if\\s+exists)?)\\s+(`?\\w+`?\\s*\\.\\s*)?`?pos_audit_log\\b")

// TestAppendOnlyGuardCatchesEveryForm checks the guard's own pattern.
func TestAppendOnlyGuardCatchesEveryForm(t *testing.T) {
	for _, sql := range []string{
		"UPDATE pos_audit_log SET note = ''",
		"update `pos_audit_log` set note = ''",
		"UPDATE onion.pos_audit_log SET note = ''",
		"UPDATE `onion`.`pos_audit_log` SET note = ''",
		"UPDATE IGNORE pos_audit_log SET note = ''",
		"DELETE FROM pos_audit_log WHERE id = 1",
		"DELETE QUICK FROM `pos_audit_log`",
		"delete from onion . pos_audit_log",
		"TRUNCATE TABLE pos_audit_log",
		"TRUNCATE `pos_audit_log`",
		"REPLACE INTO pos_audit_log (id) VALUES (1)",
		"DROP TABLE IF EXISTS `pos_audit_log`",
	} {
		if !writesToHistory.MatchString(sql) {
			t.Errorf("guard missed %q", sql)
		}
	}
	for _, sql := range []string{
		"INSERT INTO pos_audit_log (id) VALUES (1) ON DUPLICATE KEY UPDATE id = LAST_INSERT_ID(id)",
		"SELECT after_state FROM pos_audit_log",
		"ALTER TABLE pos_audit_log ADD COLUMN note varchar(1)",
		"UPDATE pos_audit_logs_archive SET x = 1",
	} {
		if writesToHistory.MatchString(sql) {
			t.Errorf("guard flagged %q", sql)
		}
	}
}

// TestHistoryIsAppendOnly fails when any shipped query or Go code can update,
// delete, replace or drop History lines. A correction is a new line pointing
// at the old one (decision 43), so nothing outside tests may do this.
func TestHistoryIsAppendOnly(t *testing.T) {
	root := filepath.Join("..", "..", "..", "..")
	if _, err := os.Stat(filepath.Join(root, "go.mod")); err != nil {
		t.Fatalf("onion root not found from %s: %v", root, err)
	}
	var found []string
	err := filepath.WalkDir(root, func(path string, d fs.DirEntry, err error) error {
		if err != nil {
			return err
		}
		if d.IsDir() {
			switch d.Name() {
			case ".git", "node_modules", "vendor", "gen":
				return filepath.SkipDir
			}
			return nil
		}
		name := d.Name()
		if strings.HasSuffix(name, "_test.go") || !(strings.HasSuffix(name, ".go") || strings.HasSuffix(name, ".sql")) {
			return nil
		}
		raw, readErr := os.ReadFile(path)
		if readErr != nil {
			return readErr
		}
		if loc := writesToHistory.FindIndex(raw); loc != nil {
			found = append(found, path+": "+string(raw[loc[0]:loc[1]]))
		}
		return nil
	})
	if err != nil {
		t.Fatal(err)
	}
	if len(found) > 0 {
		t.Fatalf("History must be append-only, but these change or remove lines:\n%s", strings.Join(found, "\n"))
	}
}
