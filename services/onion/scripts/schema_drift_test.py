import unittest

from schema_drift import REGISTRY, drift, recorded

CARDS = "CREATE TABLE IF NOT EXISTS `cards` (`id` bigint, `color` varchar(9) DEFAULT '#fff, (x)', KEY `k` (`id`));\n"
LEDGER = "CREATE TABLE IF NOT EXISTS `ledger` (`id` bigint, `card_id` bigint);\n"
WITH_PIN = CARDS.replace("KEY `k`", "`pin` char(4), KEY `k`")
OLD = {"pos/schema.sql": CARDS}


class DriftTest(unittest.TestCase):
    def test_a_table_only_in_a_recorded_file_is_lost(self):
        # How production missed the gift card ledger.
        self.assertEqual(drift(OLD, {"pos/schema.sql": CARDS + LEDGER}), ["ledger"])
        self.assertEqual(drift(OLD, {"pos/schema.sql": CARDS + LEDGER, "pos/ledger.sql": LEDGER}), [])

    def test_a_column_only_in_a_recorded_file_is_lost(self):
        changed = {"pos/schema.sql": WITH_PIN}
        self.assertEqual(drift(OLD, changed), ["cards.pin"])
        # Creating the table again changes nothing where it exists.
        self.assertEqual(drift(OLD, {**changed, "pos/pin.sql": WITH_PIN}), ["cards.pin"])
        guarded = "SET @sql := IF(@missing, 'ALTER TABLE `cards` ADD COLUMN `pin` char(4)', 'SELECT 1');"
        self.assertEqual(drift(OLD, {**changed, "pos/pin.sql": guarded}), [])
        self.assertEqual(drift(OLD, {**changed, "pos/pin.sql": "ALTER TABLE cards ADD INDEX pin (id);"}), ["cards.pin"])

    def test_only_the_names_of_added_columns_count(self):
        changed = {"pos/schema.sql": WITH_PIN}
        for sql, lost in [
            ("ALTER TABLE cards ADD note int COMMENT 'add pin', ADD salt int DEFAULT 'x, add pin';", ["cards.pin"]),
            ("SET @sql := 'ALTER TABLE cards ADD COLUMN note int COMMENT ''it, add pin''';", ["cards.pin"]),
            ("-- ALTER TABLE cards ADD COLUMN pin char(4);", ["cards.pin"]),
            ("ALTER TABLE cards ADD COLUMN (note decimal(18, 2), pin char(4));", []),
            ("ALTER TABLE cards ADD (pin char(4), KEY k2 (id));", []),
            ("ALTER TABLE cards ADD note int DEFAULT '', ADD COLUMN IF NOT EXISTS `pin` char(4) DEFAULT '';", []),
            ("ALTER TABLE cards RENAME COLUMN color TO pin;", []),
            ("ALTER TABLE cards DROP KEY k, CHANGE color pin char(4);", []),
        ]:
            with self.subTest(sql):
                self.assertEqual(drift(OLD, {**changed, "pos/pin.sql": sql}), lost)

    def test_an_edit_to_a_recorded_migration_is_lost(self):
        old = {**OLD, "pos/pin.sql": "ALTER TABLE cards ADD COLUMN pin char(4);"}
        new = {**old, "pos/pin.sql": old["pos/pin.sql"] + "ALTER TABLE cards ADD COLUMN salt char(4);"}
        self.assertEqual(drift(old, new), ["cards.salt"])

    def test_what_databases_already_have_is_not_reported(self):
        old = {**OLD, "pos/pin.sql": "ALTER TABLE cards ADD COLUMN pin char(4);"}
        self.assertEqual(drift(old, {**old, "pos/schema.sql": WITH_PIN}), [])
        self.assertEqual(drift({"pos/schema.sql": WITH_PIN}, OLD), [])

    def test_a_new_table_needs_all_its_columns_in_the_migration(self):
        longer = LEDGER.replace("`card_id` bigint", "`card_id` bigint, `note` text")
        self.assertEqual(drift(OLD, {"pos/schema.sql": CARDS + longer, "pos/ledger.sql": LEDGER}), ["ledger.note"])

    def test_names_come_from_the_registry_and_from_migration_files(self):
        files = {
            REGISTRY: "# name\tsources\nstore/schema.sql\ta.sql|b.sql\n",
            "a.sql": "A",
            "b.sql": "B",
            "internal/modules/pos/sql/migration_1.sql": "C",
            "internal/modules/pos/sql/notes.sql": "D",
        }
        expected = {"store/schema.sql": "A\n\nB", "internal/modules/pos/sql/migration_1.sql": "C"}
        self.assertEqual(recorded(files), expected)


if __name__ == "__main__":
    unittest.main()
