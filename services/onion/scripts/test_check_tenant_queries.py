#!/usr/bin/env python3
"""Unit tests for check_tenant_queries.py."""

import os
import tempfile
import unittest

import check_tenant_queries as checker


class TestCheckTenantQueries(unittest.TestCase):
    def _write(self, root, rel, content):
        path = os.path.join(root, rel)
        os.makedirs(os.path.dirname(path), exist_ok=True)
        with open(path, "w", encoding="utf-8") as fh:
            fh.write(content)

    def test_catches_unscoped_read_update_delete_by_id(self):
        with tempfile.TemporaryDirectory() as tmp:
            self._write(
                tmp,
                "internal/modules/pos/sql/schema/pos/schema.sql",
                "CREATE TABLE pos_orders (\n  id BIGINT NOT NULL,\n  business_id BIGINT NOT NULL\n);\n",
            )
            self._write(
                tmp,
                "internal/modules/pos/orders/sql/queries/orders.sql",
                "-- name: GetBad :one\nSELECT * FROM pos_orders WHERE id = ?;\n\n"
                "-- name: UpdateBad :exec\nUPDATE pos_orders SET total = 1 WHERE id = ?;\n\n"
                "-- name: DeleteBad :exec\nDELETE FROM pos_orders WHERE id = ?;\n\n"
                "-- name: GetGood :one\nSELECT * FROM pos_orders WHERE business_id = ? AND id = ?;\n",
            )
            _, violations, _ = checker.check_root(tmp, allowlist=set())
            names = {v[1] for v in violations}
            self.assertEqual(names, {"GetBad", "UpdateBad", "DeleteBad"})

    def test_catches_unscoped_pos_session_id_query(self):
        with tempfile.TemporaryDirectory() as tmp:
            self._write(
                tmp,
                "internal/modules/pos/sql/schema/pos/schema.sql",
                "CREATE TABLE pos_orders (\n  id BIGINT NOT NULL,\n  business_id BIGINT NOT NULL,\n  session_id BIGINT\n);\n",
            )
            self._write(
                tmp,
                "internal/modules/pos/orders/sql/queries/orders.sql",
                "-- name: TotalsBySessionBad :one\nSELECT COUNT(*) FROM pos_orders WHERE session_id = ?;\n\n"
                "-- name: TotalsBySessionGood :one\nSELECT COUNT(*) FROM pos_orders WHERE business_id = ? AND session_id = ?;\n",
            )
            _, violations, _ = checker.check_root(tmp, allowlist=set())
            self.assertEqual([v[1] for v in violations], ["TotalsBySessionBad"])

    def test_catches_unscoped_pos_raw_go_sql(self):
        with tempfile.TemporaryDirectory() as tmp:
            self._write(
                tmp,
                "internal/modules/pos/sql/schema/pos/schema.sql",
                "CREATE TABLE pos_orders (\n  id BIGINT NOT NULL,\n  business_id BIGINT NOT NULL\n);\n",
            )
            self._write(
                tmp,
                "internal/modules/pos/orders/internal/infrastructure/repo.go",
                'package infrastructure\nconst q = `UPDATE pos_orders SET status = "void" WHERE id = ?`\n',
            )
            _, violations, _ = checker.check_root(tmp, allowlist=set())
            self.assertEqual(len(violations), 1)
            self.assertEqual(violations[0][2], "UPDATE")


if __name__ == "__main__":
    unittest.main()
