"""Production ordering policy. Run inside the target's GitHub concurrency group."""
import json
import os
from pathlib import Path
import re
import subprocess
import sys
from urllib.error import HTTPError
from urllib.request import Request, urlopen


def version(tag):
    if not re.fullmatch(r"rtylr-v[0-9]+\.[0-9]+\.[0-9]+", tag):
        raise ValueError("Unknown release version")
    return tuple(map(int, tag[7:].split(".")))


def override(env):
    if env.get("ALLOW_ROLLBACK") != "true":
        return False
    caller = env["GITHUB_REPOSITORY"] + "/.github/workflows/redeploy.yml@refs/heads/main"
    if env["GITHUB_EVENT_NAME"] != "workflow_dispatch" or env["GITHUB_WORKFLOW_REF"] != caller:
        raise ValueError("Rollback requires manual Redeploy release from main")
    print(f"::warning::Explicit rollback enabled by {env['GITHUB_ACTOR']} for {env['SOURCE_REF']}")
    return True


def check_ecs(tag, targets, definitions, rollback):
    candidate = version(tag)
    if not targets or not definitions:
        raise ValueError("Missing ECS promotion state")
    for definition in definitions:
        images = {item["name"]: item["image"] for item in definition["containerDefinitions"]}
        if not images:
            raise ValueError("Empty ECS task definition")
        for target in targets:
            name = target["container"]
            # Rendering already requires the target in the new family revision.
            # A newly added container has no prior image in older revisions.
            if name not in images:
                continue
            image = images[name]
            repository, _, current = image.rpartition(":")
            if not repository.endswith("/" + target["image_repository"]):
                raise ValueError(f"Unexpected image repository for {name}")
            if version("rtylr-v" + current) > candidate and not rollback:
                raise ValueError(f"Stale release {tag}: {name} already at {current}")


def git(*args):
    return subprocess.check_output(["git", *args], text=True).strip()


def check_pages(tag, project, rollback, confirm=False):
    candidate = version(tag)
    head = git("rev-parse", "HEAD")
    if git("rev-parse", f"refs/tags/{tag}^{{commit}}") != head:
        raise ValueError("Pages checkout does not match release")
    production = project["canonical_deployment"]
    if confirm:
        return bool(production and production["latest_stage"]["status"] == "success"
                    and production["deployment_trigger"]["metadata"]["commit_hash"] == head)
    latest = project.get("latest_deployment")
    if latest and latest["environment"] == "production" and latest["latest_stage"]["status"] not in (
        "success", "failure", "canceled"
    ):
        raise ValueError("Another Pages production deployment is still pending")
    if production is None:
        return True
    current = production["deployment_trigger"]["metadata"]["commit_hash"]
    if not re.fullmatch("[0-9a-f]{40}", current):
        raise ValueError("Missing production commit")
    if not rollback:
        # Older Wrangler uploads have a commit hash but no release label.
        if subprocess.run(["git", "merge-base", "--is-ancestor", current, head]).returncode:
            raise ValueError(f"Stale or divergent Pages release {tag} against {current}")
        for live in git("tag", "--points-at", current, "--list", "rtylr-v*").splitlines():
            if version(live) > candidate:
                raise ValueError(f"Stale Pages release {tag}: already at {live}")
    return True


def project_state(env):
    url = (f"https://api.cloudflare.com/client/v4/accounts/{env['CLOUDFLARE_ACCOUNT_ID']}"
           f"/pages/projects/{env['PROJECT_NAME']}")
    request = Request(url, headers={"Authorization": "Bearer " + env["CLOUDFLARE_API_TOKEN"]})
    try:
        with urlopen(request, timeout=15) as response:
            data = json.load(response)
    except HTTPError as error:
        if error.code == 404:
            sys.exit(44)
        raise
    if data["success"] is not True:
        raise ValueError("Cannot verify Pages production state")
    return data["result"]


if __name__ == "__main__":
    env = os.environ
    tag = env["SOURCE_REF"]
    mode = sys.argv[1]
    if mode == "ecs":
        if tag != "rtylr-v" + env["VERSION"]:
            raise ValueError("ECS image and release differ")
        check_ecs(tag, json.loads(env["CONTAINERS"]),
                  [json.loads(Path(p).read_text()) for p in sys.argv[2:]], override(env))
    elif mode in ("pages", "confirm"):
        if not check_pages(tag, project_state(env), mode == "pages" and override(env), mode == "confirm"):
            sys.exit(1)
    else:
        raise ValueError("Unknown deployment target")
