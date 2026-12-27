import os
import tempfile
import unittest

from release_guard import check_ecs, check_pages, git, override


class ReleaseOrder(unittest.TestCase):
    def test_late_ecs_build_checks_both_running_and_desired_images(self):
        targets = [{"container": name, "image_repository": name} for name in ("api", "worker")]

        def task(api, worker):
            return {"containerDefinitions": [
                {"name": "api", "image": "registry/api:" + api},
                {"name": "worker", "image": "registry/worker:" + worker},
            ]}

        old = task("12.4.0", "12.4.0")
        before_worker = {"containerDefinitions": old["containerDefinitions"][:1]}
        check_ecs("rtylr-v12.4.2", targets, [before_worker], False)
        with self.assertRaisesRegex(ValueError, "Stale"):
            check_ecs("rtylr-v12.4.0", targets, [before_worker, task("12.4.0", "12.4.2")], False)
        with self.assertRaises(ValueError):
            check_ecs("rtylr-v12.4.0", targets, [{"containerDefinitions": []}], False)
        for newer in (task("12.4.2", "12.4.0"), task("12.4.0", "12.4.2")):
            for states in ([old, newer], [newer, old]):
                with self.assertRaisesRegex(ValueError, "Stale"):
                    check_ecs("rtylr-v12.4.0", targets, states, False)
                check_ecs("rtylr-v12.4.0", targets, states, True)
                check_ecs("rtylr-v12.4.2", targets, states, False)
                check_ecs("rtylr-v12.4.10", targets, states, False)
        with self.assertRaises(ValueError):
            check_ecs("rtylr-v12.4.2", targets, [task("latest", "12.4.0")], False)

    def test_only_explicit_manual_redeploy_on_main_can_override(self):
        env = dict(GITHUB_EVENT_NAME="workflow_dispatch", GITHUB_REPOSITORY="org/repo",
                   GITHUB_WORKFLOW_REF="org/repo/.github/workflows/redeploy.yml@refs/heads/main",
                   SOURCE_REF="rtylr-v12.4.0", GITHUB_ACTOR="test")
        self.assertFalse(override(env))
        env["ALLOW_ROLLBACK"] = "true"
        self.assertTrue(override(env))
        for change in ({"GITHUB_EVENT_NAME": "push"},
                       {"GITHUB_WORKFLOW_REF": env["GITHUB_WORKFLOW_REF"].replace("main", "other")},
                       {"GITHUB_WORKFLOW_REF": env["GITHUB_WORKFLOW_REF"].replace("redeploy", "release")}):
            with self.assertRaises(ValueError):
                override(env | change)

    def test_pages_out_of_order_using_real_git_history(self):
        directory = tempfile.TemporaryDirectory()
        self.addCleanup(directory.cleanup)
        self.addCleanup(os.chdir, os.getcwd())
        os.chdir(directory.name)
        git("init", "-q")
        old, new = "rtylr-v12.4.0", "rtylr-v12.4.2"
        for tag in (old, new):
            git("-c", "user.name=CI", "-c", "user.email=ci@example.org",
                "commit", "--allow-empty", "-m", tag)
            git("tag", tag)
        metadata = {"commit_hash": git("rev-parse", new)}
        project = {"canonical_deployment": {"deployment_trigger": {"metadata": metadata},
                                             "latest_stage": {"status": "success"}}}
        self.assertTrue(check_pages(new, project, False, confirm=True))
        git("checkout", "-q", "--detach", old)
        with self.assertRaisesRegex(ValueError, "Stale"):
            check_pages(old, project, False)
        self.assertTrue(check_pages(old, project, True))
        self.assertFalse(check_pages(old, project, False, confirm=True))
        metadata["commit_hash"] = git("rev-parse", old)
        self.assertTrue(check_pages(old, project, False))
        git("checkout", "-q", "--detach", new)
        self.assertTrue(check_pages(new, project, False))
        self.assertTrue(check_pages(new, {"canonical_deployment": None}, False))
        with self.assertRaises(KeyError):
            check_pages(new, {}, False)
        project["latest_deployment"] = {"environment": "production", "latest_stage": {"status": "active"}}
        with self.assertRaisesRegex(ValueError, "pending"):
            check_pages(new, project, False)
