#!/bin/bash
# scripts/migrate.sh
# Run all schema SQL files in order against the configured database.
# Each file is recorded in schema_migrations once applied — re-runs are skipped.
#
# Required environment variables:
#   DB_HOST     - Database host (default: localhost)
#   DB_PORT     - Database port (default: 3306)
#   DB_USER     - Database user
#   DB_PASSWORD - Database password
#   DB_NAME     - Database name
#
# DATABASE_URL is accepted instead, and is what production actually sets: the
# deployed task definition carries a DSN and no DB_* variables at all (see
# resolve_main_database_settings in crates/platform/src/config.rs). Without this
# the container would default DB_HOST to localhost and cheerfully migrate
# nothing. An explicitly set DB_* still wins over the DSN.

set -eo pipefail

# Migration tasks borrow the API task's container environment, where TMPDIR
# points at the shared media volume that this task does not mount.
if [ -z "${TMPDIR:-}" ] || [ ! -d "$TMPDIR" ]; then
    export TMPDIR=/tmp
fi

SCRIPT_DIR_EARLY="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
# shellcheck source=./dsn.sh
source "$SCRIPT_DIR_EARLY/dsn.sh"
export_db_vars_from_dsn

DB_HOST="${DB_HOST:-localhost}"
DB_PORT="${DB_PORT:-3306}"
DB_USER="${DB_USER:?DB_USER is required}"
DB_PASSWORD="${DB_PASSWORD:?DB_PASSWORD is required}"
DB_NAME="${DB_NAME:?DB_NAME is required}"

SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
PROJECT_ROOT="$(cd "$SCRIPT_DIR/.." && pwd)"
SCHEMA_REGISTRY="$PROJECT_ROOT/internal/platform/database/schema_registry.tsv"
if [ ! -f "$SCHEMA_REGISTRY" ]; then
    echo "Schema registry not found: $SCHEMA_REGISTRY" >&2
    exit 1
fi

mysql_cmd() {
    # The CLI otherwise negotiates latin1, which cannot represent the emoji
    # defaults used by flow/schema.sql and other schemas.
    MYSQL_PWD="$DB_PASSWORD" mysql \
        --default-character-set=utf8mb4 \
        --host="$DB_HOST" \
        --port="$DB_PORT" \
        --user="$DB_USER" \
        "$@" \
        "$DB_NAME"
}

echo "Running migrations against $DB_USER@$DB_HOST:$DB_PORT/$DB_NAME"

# Bootstrap the tracking table on first run.
mysql_cmd <<'SQL'
CREATE TABLE IF NOT EXISTS schema_migrations (
    filename VARCHAR(255) NOT NULL PRIMARY KEY,
    applied_at TIMESTAMP DEFAULT CURRENT_TIMESTAMP
);
SQL

already_applied() {
    local filename="$1"
    local count
    count=$(mysql_cmd -sN -e "SELECT COUNT(*) FROM schema_migrations WHERE filename = '$filename';" 2>/dev/null)
    [ "$count" -gt 0 ]
}

record_applied() {
    local filename="$1"
    mysql_cmd -e "INSERT IGNORE INTO schema_migrations (filename) VALUES ('$filename');" 2>/dev/null
}

APPLIED=0
SKIPPED=0
FAILED=0
OUTPUT_FILE="$(mktemp)"
MIGRATION_SQL_FILE="$(mktemp)"
trap 'rm -f "$OUTPUT_FILE" "$MIGRATION_SQL_FILE"' EXIT

# Files that cannot run against this database at all, as opposed to files that
# merely have to run last. Deferring is not the same thing: a deferred file is
# still applied, just at the end, so it still fails and still exits non-zero.
#
# console_stats_summary.sql installs 14 triggers, and managed MySQL refuses
# those without SUPER while binary logging is on:
#
#   ERROR 1419 (HY000): You do not have the SUPER privilege and binary logging
#   is enabled
#
# So it has never applied to the hosted database and cannot until either an RDS
# parameter group sets log_bin_trust_function_creators, or console stats are
# counted without triggers. Skipping it loses nothing that works today: the
# console_stats table already exists from the partial application, and only the
# triggers that would maintain it are missing, which was already true.
unsupported_migrations=(
    "migrations/console_stats_summary.sql"
)

is_unsupported() {
    local filename="$1"
    local entry
    for entry in "${unsupported_migrations[@]}"; do
        if [ "$filename" = "$entry" ]; then
            return 0
        fi
    done
    return 1
}

apply_migration() {
    local filename="$1"
    local file_path="$2"

    if already_applied "$filename"; then
        echo "  ✓ $filename (already applied)"
        SKIPPED=$((SKIPPED + 1))
        return
    fi

    echo "  → $filename"
    if mysql_cmd < "$file_path" >"$OUTPUT_FILE" 2>&1; then
        # Keep affected-row output and server warnings visible to the operator.
        # Warnings are part of the migration evidence and must not be hidden.
        cat "$OUTPUT_FILE"
    else
        local status=$?
        cat "$OUTPUT_FILE"
        echo "    ✗ $filename failed; it was not recorded as applied" >&2
        FAILED=$((FAILED + 1))
        echo ""
        echo "❌ Migrations stopped. Applied: $APPLIED, Skipped: $SKIPPED, Failed: $FAILED."
        exit "$status"
    fi
    if ! record_applied "$filename"; then
        echo "    ✗ could not record $filename as applied" >&2
        FAILED=$((FAILED + 1))
        echo ""
        echo "❌ Migrations stopped. Applied: $APPLIED, Skipped: $SKIPPED, Failed: $FAILED."
        exit 1
    fi
    APPLIED=$((APPLIED + 1))
}

while IFS=$'\t' read -r filename source_paths; do
    [[ -z "$filename" || "$filename" == \#* ]] && continue

    if is_unsupported "$filename"; then
        echo "  ~ $filename (skipped: unsupported by this database)"
        continue
    fi

    : > "$MIGRATION_SQL_FILE"
    IFS='|' read -r -a sources <<< "$source_paths"
    for source in "${sources[@]}"; do
        file_path="$PROJECT_ROOT/$source"
        if [ ! -f "$file_path" ]; then
            echo "Schema source for $filename not found: $file_path" >&2
            exit 1
        fi
        cat "$file_path" >> "$MIGRATION_SQL_FILE"
        printf '\n\n' >> "$MIGRATION_SQL_FILE"
    done
    apply_migration "$filename" "$MIGRATION_SQL_FILE"
done < "$SCHEMA_REGISTRY"

# Module-owned migrations live under internal/modules beside their schemas,
# including capabilities nested beneath bounded-context roots. Apply them after
# canonical schemas.
while IFS= read -r f; do
    apply_migration "${f#"$PROJECT_ROOT/"}" "$f"
done < <(find "$PROJECT_ROOT/internal/modules" -type f -path '*/sql/migration_*.sql' | sort)

echo ""
echo "✅ Migrations complete. Applied: $APPLIED, Skipped: $SKIPPED, Failed: $FAILED."
