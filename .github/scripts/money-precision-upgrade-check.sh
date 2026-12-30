#!/usr/bin/env bash
# Usage: MYSQL_PWD=... money-precision-upgrade-check.sh <fresh database> <file.sql> <seed.sql> <table>...
# A fresh database already has the wide columns, so rerunning a precision file
# there only proves its no-op path. This rebuilds the tables as they were before
# the file, decimal(10,2), adds the seed rows, runs the file twice, and expects
# the same rows, and the same tables as a fresh install.
set -euo pipefail
shopt -s inherit_errexit

fresh=$1 file=$2 seed=$3
shift 3
db=moneyupgrade
sql() { mysql --default-character-set=utf8mb4 -h"${DB_HOST:-127.0.0.1}" -P"${DB_PORT:-33306}" -uroot -N "$@"; }
definitions() { for t in "${tables[@]}"; do sql "$1" -e "SHOW CREATE TABLE $t" | sed 's/ AUTO_INCREMENT=[0-9]*//'; done; }
rows() { for t in "${tables[@]}"; do sql "$db" -e "SELECT * FROM $t ORDER BY id"; done; }
# pos_refunds.cash_amount was added wide, after these files, so none widens it.
wide() { sql "$db" -e "SELECT CONCAT(TABLE_NAME,'.',COLUMN_NAME) FROM INFORMATION_SCHEMA.COLUMNS WHERE TABLE_SCHEMA='$db' AND COLUMN_TYPE='decimal(18,2)' AND CONCAT(TABLE_NAME,'.',COLUMN_NAME) <> 'pos_refunds.cash_amount'"; }

tables=("$@")
sql -e "DROP DATABASE IF EXISTS $db; CREATE DATABASE $db"
for t in "${tables[@]}"; do sql "$db" -e "CREATE TABLE $t LIKE $fresh.$t"; done
sed 's/decimal(18,2)/decimal(10,2)/g; s/NUMERIC_PRECISION < 18/NUMERIC_PRECISION > 10/' "$file" | sql "$db" >/dev/null
missed=$(wide)
[ -z "$missed" ] || { echo "$file does not widen: $missed" >&2; exit 1; }
sql "$db" < "$seed"
for t in "${tables[@]}"; do
  [ "$(sql "$db" -e "SELECT COUNT(*) FROM $t")" -gt 0 ] || { echo "the seed added no rows to $t" >&2; exit 1; }
done
before=$(rows)

sql "$db" < "$file" >/dev/null
once=$(definitions "$db")
sql "$db" < "$file" >/dev/null

same() { [ "$2" = "$3" ] || { printf '%s\n--- expected\n%s\n--- got\n%s\n' "$1" "$2" "$3" >&2; exit 1; }; }
same "the rows changed" "$before" "$(rows)"
same "the second run changed the tables" "$once" "$(definitions "$db")"
same "the tables differ from a fresh install" "$(definitions "$fresh")" "$once"
sql -e "DROP DATABASE $db"
echo "$file: ${#tables[@]} tables widened, rows and definitions match"
