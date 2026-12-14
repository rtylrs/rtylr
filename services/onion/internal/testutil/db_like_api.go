package testutil

import (
	"database/sql"
	"fmt"
	"testing"
)

// OpenDBLikeAPI returns a handle that connects the way the API does, with
// interpolateParams. The driver then writes values into the SQL text itself,
// so an empty value reaches a JSON column as an empty string, which OpenDB's
// server-side prepared statements send as NULL and never show. Use it for a
// test about what a query stores. It skips without DB_HOST, like OpenDB.
func OpenDBLikeAPI(tb testing.TB) *sql.DB {
	tb.Helper()
	OpenDB(tb)
	dsn := fmt.Sprintf(
		"%s:%s@tcp(%s:%s)/%s?parseTime=true&loc=UTC&charset=utf8mb4&collation=utf8mb4_unicode_ci&interpolateParams=true",
		envOr("DB_USER", "onion"), envOr("DB_PASSWORD", "onionpw"), envOr("DB_HOST", ""), envOr("DB_PORT", "3306"), envOr("DB_NAME", "onion_test"),
	)
	db, err := sql.Open("mysql", dsn)
	if err != nil {
		tb.Fatalf("sql.Open: %v", err)
	}
	tb.Cleanup(func() { _ = db.Close() })
	return db
}
