import os
from pathlib import Path
import tempfile
import unittest

from catch_up import behind, newest
from release_guard import git

DELIVERED = "services/onion/orders.rs"


class CatchUp(unittest.TestCase):
    def setUp(self):
        directory = tempfile.TemporaryDirectory()
        self.addCleanup(directory.cleanup)
        self.addCleanup(os.chdir, os.getcwd())
        os.chdir(directory.name)
        git("init", "-q")
        self.release("rtylr-v12.6.9", DELIVERED, "clients/web/docs/a.md", "services/searxng/a")
        self.release("rtylr-v12.6.10", DELIVERED)
        self.release("rtylr-v12.6.11", "clients/web/docs/a.md")

    def release(self, tag, *files):
        for name in files:
            Path(name).parent.mkdir(parents=True, exist_ok=True)
            Path(name).write_text(tag)
        git("add", "-A")
        git("-c", "user.name=CI", "-c", "user.email=ci@example.org", "commit", "-qm", tag)
        git("tag", tag)

    def apps(self, live, latest="rtylr-v12.6.11", redeploys=(), releases=()):
        return [target["app"] for target in behind(live, latest, redeploys, releases)]

    def test_ships_a_change_whose_deploy_was_lost_behind_an_unrelated_release(self):
        live = {"onion-api": "rtylr-v12.6.9", "onion-worker": "rtylr-v12.6.10",
                "searxng": "rtylr-v12.6.9", "docs": git("rev-parse", "rtylr-v12.6.10")}
        self.assertEqual(self.apps(live), ["onion-api", "docs"])

    def test_leaves_targets_alone_when_only_other_code_changed(self):
        self.assertEqual(self.apps({"onion-api": "rtylr-v12.6.10", "docs": "rtylr-v12.6.11"}), [])

    def test_ships_a_target_that_was_never_deployed(self):
        self.assertEqual(self.apps({"docs": None, "landing": None}), ["docs"])

    def test_orders_releases_by_number(self):
        self.assertEqual(newest(["rtylr-v12.6.9", "rtylr-v12.6.11", "rtylr-v12.6.10"]), "rtylr-v12.6.11")

    def test_keeps_a_rollback_until_the_target_changes_again(self):
        live = {"onion-api": "rtylr-v12.6.9", "docs": "rtylr-v12.6.9"}
        releases = [{"tag_name": f"rtylr-v12.6.{number}", "published_at": f"2026-12-29T{number}:00:00Z"}
                    for number in (10, 11, 12)]
        rollback = {"display_title": "Redeploy onion-api from rtylr-v12.6.9 (rollback)",
                    "created_at": "2026-12-29T10:30:00Z"}
        self.assertEqual(self.apps(live, redeploys=[rollback], releases=releases), ["docs"])
        everything = rollback | {"display_title": "Redeploy all from rtylr-v12.6.9 (rollback)",
                                 "created_at": "2026-12-29T11:30:00Z"}
        self.assertEqual(self.apps(live, redeploys=[everything], releases=releases), [])
        plain = rollback | {"display_title": "Redeploy onion-api from rtylr-v12.6.9"}
        self.assertEqual(self.apps(live, redeploys=[plain], releases=releases), ["onion-api", "docs"])
        self.release("rtylr-v12.6.12", DELIVERED)
        self.assertEqual(self.apps(live, "rtylr-v12.6.12", [everything], releases), ["onion-api"])


if __name__ == "__main__":
    unittest.main()
