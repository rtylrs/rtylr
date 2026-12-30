"""Finds deploy targets whose live version misses changes that are already released.

release.yml plans each deploy from the previous tag, so a deploy that failed or
was cancelled is not planned again. This compares with what production runs.
"""
import json
import os
from pathlib import Path
import subprocess
import sys
import tempfile

from release_guard import git, project_state, version

SCRIPTS = Path(__file__).resolve().parent
RELEASED_PATHS = ("clients/", "services/", "voxie/", ".github/workflows/release.yml")


def newest(tags):
    return max(tags, key=version, default=None)


def changed(base, head):
    return git("diff", "--name-only", "--no-renames", base, head).splitlines()


def touched(files):
    """The deploy targets these files belong to, in the shape deploy.yml takes."""
    with tempfile.TemporaryDirectory() as directory:
        listing, output = Path(directory, "files"), Path(directory, "output")
        listing.write_text("".join(f"{name}\n" for name in files))
        subprocess.run([SCRIPTS / "plan-deploys.sh", "files", listing], check=True,
                       env=os.environ | {"GITHUB_OUTPUT": str(output)})
        lines = dict(line.split("=", 1) for line in output.read_text().splitlines())
    return {target["app"]: target for kind in ("pages", "ecs") for target in json.loads(lines[kind])}


def rollback_base(app, live_tags, redeploys, releases):
    """The newest release that existed when someone rolled this target back to what is live.

    Changes up to it were rolled back on purpose. Later ones still have to ship.
    """
    titles = {f"Redeploy {name} from {tag} (rollback)" for name in (app, "all") for tag in live_tags}
    times = [run["created_at"] for run in redeploys if run["display_title"] in titles]
    if not times:
        return None
    return newest(item["tag_name"] for item in releases
                  if item["tag_name"].startswith("rtylr-v") and item["published_at"] <= max(times))


def behind(live, latest, redeploys, releases):
    """Targets to ship, given each target's live commit or tag."""
    selected = []
    for app, commit in live.items():
        target = commit and touched(changed(commit, latest)).get(app)
        if commit is None:
            target = touched(git("ls-tree", "-r", "--name-only", latest).splitlines()).get(app)
        status = "behind" if target else "up to date"
        if target and commit:
            tags = git("tag", "--points-at", commit, "--list", "rtylr-v*").splitlines()
            base = rollback_base(app, tags, redeploys, releases)
            if base and app not in touched(changed(base, latest)):
                status, target = "held by a rollback", None
                print(f"::warning::{app} stays on {tags[0]}: it was rolled back on purpose")
        print(f"{app}: live {commit or 'nothing'}, newest release {latest}, {status}")
        if target:
            selected.append(target)
    return selected


def live_versions(targets, env):
    live, images = {}, {}
    for target in targets:
        if target["type"] == "pages":
            production = project_state(env | {"PROJECT_NAME": target["project_name"]})["canonical_deployment"]
            live[target["app"]] = production and production["deployment_trigger"]["metadata"]["commit_hash"]
            continue
        service = (target["cluster"], target["service"])
        if service not in images:
            images[service] = service_images(*service)
        # A missing container is an infrastructure change, which a deploy cannot make.
        repository, _, tag = images[service][target["container"]].rpartition(":")
        if not repository.endswith("/" + target["image_repository"]):
            raise ValueError(f"Unexpected image repository for {target['app']}")
        live[target["app"]] = f"rtylr-v{tag}"
        version(live[target["app"]])
    return live


def aws(*args):
    return json.loads(subprocess.check_output(["aws", "ecs", *args, "--output", "json"], text=True))


def service_images(cluster, service):
    definition = aws("describe-services", "--cluster", cluster, "--services", service)["services"][0]["taskDefinition"]
    containers = aws("describe-task-definition", "--task-definition", definition)["taskDefinition"]["containerDefinitions"]
    return {item["name"]: item["image"] for item in containers}


def api(path):
    return json.loads(subprocess.check_output(
        ["gh", "api", f"repos/{os.environ['GITHUB_REPOSITORY']}/{path}"], text=True))


def active_runs():
    return [run["html_url"] for workflow in ("release.yml", "redeploy.yml")
            for run in api(f"actions/workflows/{workflow}/runs?per_page=100")["workflow_runs"]
            if run["status"] != "completed"]


def main(env):
    # The last of these runs to finish starts this check again.
    active = active_runs()
    if active:
        print("Waiting for", *active)
        return
    latest = newest(git("tag", "--merged", "HEAD", "--list", "rtylr-v*").splitlines())
    unreleased = [name for name in changed(latest, "HEAD") if name.startswith(RELEASED_PATHS)]
    if unreleased:
        # Only a push gets a second attempt, so a broken release cannot loop.
        if env["TRIGGER_EVENT"] == "workflow_dispatch":
            raise ValueError(f"main has {len(unreleased)} changed files that no release contains")
        subprocess.run(["gh", "workflow", "run", "release.yml", "--ref", "main"], check=True)
        print(f"main has changes after {latest}; started another release")
        return
    targets = json.loads((SCRIPTS.parent / "deploy-targets.json").read_text())
    selected = behind(live_versions(targets, env), latest,
                      api("actions/workflows/redeploy.yml/runs?per_page=100")["workflow_runs"],
                      api("releases?per_page=100"))
    if not selected:
        return
    with open(env["GITHUB_OUTPUT"], "a") as output:
        for kind in ("pages", "ecs"):
            entries = [target for target in selected if target["type"] == kind]
            print(f"{kind}={json.dumps(entries, separators=(',', ':'))}", file=output)
        print(f"release_tag={latest}\nversion={latest[7:]}", file=output)


if __name__ == "__main__":
    try:
        main(dict(os.environ))
    except ValueError as error:
        sys.exit(f"::error::{error}")
