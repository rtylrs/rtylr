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
var writesToHistory = regexp.MustCompile(`(?is)\b(update\s+pos_audit_log\b|delete\s+(\w+\s+)?from\s+pos_audit_log\b|truncate\s+(table\s+)?pos_audit_log\b|replace\s+into\s+pos_audit_log\b|drop\s+table\s+(if\s+exists\s+)?pos_audit_log\b)`)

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
