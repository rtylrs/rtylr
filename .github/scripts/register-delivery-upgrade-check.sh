#!/usr/bin/env bash
# Runs the Register delivery schema files (#2046) on tables shaped as they were
# before them, as production's are, then checks that the result matches a fresh
# install. A fresh install takes those shapes from the canonical schema and
# skips every ALTER, so without this CI never runs the upgrade steps.
#
# Usage: register-delivery-upgrade-check.sh <fresh database>
# Needs MYSQL_PWD; MYSQL_HOST and MYSQL_PORT default to CI's 127.0.0.1:33306.
set -euo pipefail

fresh=${1:?usage: register-delivery-upgrade-check.sh <fresh database>}
upgraded=deliveryupgrade
here="$(cd "$(dirname "$0")" && pwd)"
onion="$here/../../services/onion"
sql() { mysql -h"${MYSQL_HOST:-127.0.0.1}" -P"${MYSQL_PORT:-33306}" -uroot "$@"; }

sql -e "DROP DATABASE IF EXISTS $upgraded; CREATE DATABASE $upgraded"
sql "$upgraded" < "$here/register-delivery-before.sql"
# Applied to production before #2046: its supplier index on finance_bills.
sql "$upgraded" < "$onion/internal/modules/finance/sql/migration_20261222_bill_supplier_idx.sql" >/dev/null
sql "$upgraded" -e "
  CREATE TABLE pos_cash_movements LIKE $fresh.pos_cash_movements;
  ALTER TABLE pos_cash_movements DROP INDEX idx_pos_cash_movements_business_supplier;
  INSERT INTO finance_bills (owner_id,business_id,amount,due_date) VALUES (1,1,12345678.90,'2026-12-01');
  INSERT INTO finance_expenses (owner_id,business_id,description,amount,expense_date,payment_method)
    VALUES (1,1,'Ice',4.500,'2026-12-01','card');"

# Twice: the second run must find nothing left to do.
for run in 1 2; do
  for file in \
    internal/modules/pos/sql/schema/pos/zz_pos_register_deliveries.sql \
    internal/modules/finance/sql/schema/finance/zz_finance_bill_payments.sql \
    internal/modules/finance/expenses/sql/migration_20261223_expense_supplier.sql; do
    sql "$upgraded" < "$onion/$file" >/dev/null
  done
done

tables="'finance_bills','finance_bill_payments','finance_expenses','pos_cash_movements','pos_register_entry_items'"
shape() {
  sql -N -e "
    SELECT CONCAT_WS(' ', table_name, column_name, column_type, is_nullable,
                     IFNULL(column_default, 'NULL'), IFNULL(collation_name, '-'), extra)
      FROM information_schema.columns
     WHERE table_schema = '$1' AND table_name IN ($tables)
    UNION ALL
    SELECT CONCAT_WS(' ', table_name, 'index', index_name, non_unique, index_type,
                     seq_in_index, IFNULL(column_name, '-'), IFNULL(sub_part, '-'),
                     IFNULL(collation, '-'), nullable, IFNULL(expression, '-'))
      FROM information_schema.statistics
     WHERE table_schema = '$1' AND table_name IN ($tables)
    UNION ALL
    SELECT CONCAT_WS(' ', table_name, 'table', engine, table_collation)
      FROM information_schema.tables
     WHERE table_schema = '$1' AND table_name IN ($tables)" | LC_ALL=C sort
}
if ! diff <(shape "$fresh") <(shape "$upgraded"); then
  echo "The upgraded tables differ from a fresh install (< fresh, > upgraded)." >&2
  exit 1
fi

kept=$(sql -N "$upgraded" -e "
  SELECT CONCAT((SELECT CAST(amount AS CHAR) FROM finance_bills), ' ',
                (SELECT payment_method FROM finance_expenses))")
if [ "$kept" != "12345678.90 card" ]; then
  echo "The upgrade changed existing rows: $kept" >&2
  exit 1
fi
sql -e "DROP DATABASE $upgraded"
echo "Register delivery files upgrade the old tables to the fresh shape, twice over."
