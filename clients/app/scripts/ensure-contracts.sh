#!/usr/bin/env bash
# Verifies that the generated Voxie contracts match voxie/api/**/*.tsp.
#
# Contract output is generated, not committed (voxie/.gitignore excludes gen/,
# and git ls-files voxie/gen is empty), so there is no committed tree to diff
# against: regenerating to a temp dir and diffing would compare the tree against
# itself. Staleness therefore has to be decided from content, not timestamps.
#
# A present-but-stale tree is the case this exists for. Advancing across commits
# leaves the old voxie/gen and clients/packages/contracts/src in place, and an
# existence check accepts that silently. Here every operation declared in a
# service.tsp (except @Onkt.http raw handlers) must exist as a method on the
# generated Rust server trait, and every generated server.rs must correspond to
# a declared service.tsp. An orphan in either direction means a contract or
# generated server drifted.
#
# The parity check needs no network, so it runs first and always. Regeneration
# is only attempted when output is missing or parity actually failed, which
# keeps the expensive toolchain off the common path while still self-healing a
# stale tree.
#
# mtime is deliberately NOT a staleness signal: a fresh clone gives every file
# the same checkout time, and checking out an older TypeSpec contract leaves a
# *newer* mtime on generated output, so an mtime rule both false-fails and
# false-passes.
set -euo pipefail

EXIT_OK=0
EXIT_STALE=1
EXIT_LAYOUT=2
EXIT_TOOLING=3
EXIT_GENERATE=4

usage() {
  cat <<'EOF'
Usage: ensure-contracts.sh [--no-generate] [--help]

Ensures voxie/gen (Rust/TypeScript) and clients/packages/contracts/src match
voxie/api/**/*.tsp.

Nothing generated is committed, so a checkout that advanced across commits
keeps output generated for an older revision. This compares the generated Rust
servers against the TypeSpec contract sources directly, per service, and fails
if they disagree.

Options:
  --no-generate  verify only; never run `make -C voxie generate`. Use this to
                see the real drift without touching the toolchain.
  --help        show this help.

Exit codes:
  0  generated contracts match voxie/api/**/*.tsp
  1  contracts are stale, or an operation/service is missing or orphaned
  2  the in-tree voxie contracts are missing or malformed
  3  a required tool is unavailable; the check did not run and was NOT
     silently skipped
  4  `make -C voxie generate` failed

How to fix a failure:
  make -C voxie clean generate

That removes voxie/gen and clients/packages/contracts/src and rebuilds them
from voxie/api/**/*.tsp. It needs Node.js 22+ and network access for
`npm ci` (the pinned onkt CLI and TypeSpec toolchain), so run it yourself rather than
trusting this check to do it silently. This script will also run it for you when
it is needed and the toolchain is present; when it is not, it fails with exit 3
rather than passing.

Never commit voxie/gen or clients/packages/contracts/src - only the TypeSpec contract sources
under voxie/api are tracked.
EOF
}

generate_ok=1
for arg in ${1+"$@"}; do
  case "$arg" in
    --no-generate)
      generate_ok=0
      ;;
    -h | --help)
      usage
      exit "$EXIT_OK"
      ;;
    *)
      echo "::error::unknown argument '$arg' (try --help)" >&2
      exit "$EXIT_LAYOUT"
      ;;
  esac
done

fail() {
  local code="$1"
  shift
  echo "::error::$*" >&2
  exit "$code"
}

remedy() {
  cat >&2 <<'EOF'

How to fix:
  make -C voxie clean generate

That removes voxie/gen and clients/packages/contracts/src and rebuilds them
from voxie/api/**/*.tsp. It needs Node.js 22+ and network access for
`npm ci` (the pinned onkt CLI and TypeSpec toolchain), so run it yourself rather than expecting this check to do it.
To see the drift without regenerating: ./scripts/ensure-contracts.sh --no-generate
voxie/gen and clients/packages/contracts/src are gitignored output: never
commit them, only the TypeSpec contract sources under voxie/api.
EOF
}

repo_root="$(git rev-parse --show-toplevel 2>/dev/null || true)"
if [[ -z "$repo_root" || ! -f "$repo_root/voxie/onkt.toml" ]]; then
  # Git hooks can export worktree variables that make nested commands report
  # their invocation directory as the root. Resolve the monorepo by its
  # contract manifest when that reported root does not contain the source.
  repo_root="$PWD"
  while [[ "$repo_root" != / && ! -f "$repo_root/voxie/onkt.toml" ]]; do
    repo_root="$(dirname "$repo_root")"
  done
fi
if [[ ! -f "$repo_root/voxie/onkt.toml" ]]; then
  fail "$EXIT_LAYOUT" "not inside a git work tree or RTYLR checkout; cannot locate voxie/onkt.toml"
fi

voxie_dir="$repo_root/voxie"
contracts_src="$repo_root/clients/packages/contracts/src"
gen_dir="$voxie_dir/gen"
gen_rust="$gen_dir/rust"

if [[ ! -f "$voxie_dir/onkt.toml" ]]; then
  fail "$EXIT_LAYOUT" "in-tree contracts missing at $voxie_dir"
fi
if [[ ! -d "$voxie_dir/api" ]]; then
  fail "$EXIT_LAYOUT" "contract sources missing at $voxie_dir/api"
fi

for tool in python3 find grep sed tr cat rm wc; do
  if ! command -v "$tool" >/dev/null 2>&1; then
    fail "$EXIT_TOOLING" "'$tool' is not on PATH; the contracts check cannot run and was not silently skipped"
  fi
done

# Compares declared operations and generated Rust server trait methods. Raw
# @Onkt.http handlers are served by hand-written routes, not generated traits.
run_parity_check() {
  python3 - "$voxie_dir/api" "$gen_rust" <<'PY'
import re
import sys
from pathlib import Path

api = Path(sys.argv[1])
gen = Path(sys.argv[2])
services = sorted(api.rglob("service.tsp"))
if not services:
    print(f"::error::no service.tsp contracts under {api}", file=sys.stderr)
    sys.exit(2)

servers = {p.parent.relative_to(gen): p for p in gen.rglob("server.rs")} if gen.is_dir() else {}
failed = False


def normalize(name: str) -> str:
    return name.replace("_", "").lower()


def declared_operations(source: Path) -> dict[str, str]:
    lines = source.read_text().splitlines()
    operations = {}
    for index, line in enumerate(lines):
        match = re.match(r"^\s+([a-zA-Z_][a-zA-Z0-9_]*)\(", line)
        if not match:
            continue
        end = index
        while ";" not in lines[end] and end + 1 < len(lines):
            end += 1
        raw = False
        previous = index - 1
        while previous >= 0:
            text = lines[previous].strip()
            if not text or text.startswith(("//", "*", "/*", "@")):
                if "@Onkt.http" in text:
                    raw = True
                previous -= 1
                continue
            break
        name = match.group(1)
        if not raw:
            operations[normalize(name)] = name
    return operations


def generated_operations(server: Path) -> dict[str, str]:
    text = server.read_text()
    operations = {}
    for trait in re.findall(r"pub trait\s+\w+[^{]*\{(.*?)\n\}", text, re.S):
        for name in re.findall(r"\bfn\s+(?:r#)?([a-zA-Z0-9_]+)\s*\(", trait):
            operations[normalize(name)] = name
    return operations


declared_packages = set()
for source in services:
    package = source.parent.relative_to(api)
    declared_packages.add(package)
    server = gen / package / "server.rs"
    if not server.exists():
        print(
            f"::error::{server} is missing; {source} declares a service that was never generated",
            file=sys.stderr,
        )
        failed = True
        continue
    declared = declared_operations(source)
    generated = generated_operations(server)
    missing = sorted(declared[key] for key in declared.keys() - generated.keys())
    orphans = sorted(generated[key] for key in generated.keys() - declared.keys())
    if missing or orphans:
        print(
            f"::error::generated server for {package} does not match {source}",
            file=sys.stderr,
        )
    if orphans:
        print(
            "  registered in generated output but declared by no TypeSpec contract "
            f"(orphan route): {' '.join(orphans)}",
            file=sys.stderr,
        )
    if missing:
        print(
            f"  declared in TypeSpec contract but absent from generated output: {' '.join(missing)}",
            file=sys.stderr,
        )
    if missing or orphans:
        failed = True

for package, server in sorted(servers.items()):
    if package not in declared_packages:
        print(
            f"::error::{server} is generated but no service.tsp declares it",
            file=sys.stderr,
        )
        failed = True

sys.exit(1 if failed else 0)
PY
}

parity_failed=0
service_count=0
generated_count=0
if [[ -d "$contracts_src" && -d "$gen_rust" ]]; then
  service_count="$(find "$voxie_dir/api" -type f -name 'service.tsp' | wc -l | tr -d ' ')"
  generated_count="$(find "$gen_rust" -type f -name 'server.rs' | wc -l | tr -d ' ')"
  if ! run_parity_check; then
    parity_failed=1
  fi
fi

output_present=0
if [[ -d "$contracts_src" && -d "$gen_rust" ]]; then
  output_present=1
fi

# Regenerate only when something is actually wrong. Doing it unconditionally
# would put `npm ci` and a full rebuild in front of every typecheck.
if [[ $parity_failed -ne 0 || $output_present -eq 0 ]]; then
  if [[ $output_present -eq 0 ]]; then
    echo "::error::generated contracts are missing; expected $gen_rust and $contracts_src" >&2
  fi

  if [[ $generate_ok -eq 0 ]]; then
    remedy
    exit "$EXIT_STALE"
  fi

  for tool in make node npm python3; do
    if ! command -v "$tool" >/dev/null 2>&1; then
      fail "$EXIT_TOOLING" "'$tool' is not on PATH; the contracts are stale and cannot be regenerated here, so the check did not run and was not silently skipped"
    fi
  done

  echo "Generating Voxie contracts..." >&2
  if ! make -C "$voxie_dir" generate; then
    fail "$EXIT_GENERATE" "'make -C $voxie_dir generate' failed; see its output above"
  fi
  if [[ ! -d "$contracts_src" || ! -d "$gen_rust" ]]; then
    fail "$EXIT_GENERATE" "'make -C $voxie_dir generate' succeeded but left no generated output at $gen_rust / $contracts_src"
  fi

  # Re-verify against the sources. Generation is not proof: it proves the
  # generator ran, not that what it emitted matches the committed contracts.
  parity_failed=0
  service_count="$(find "$voxie_dir/api" -type f -name 'service.tsp' | wc -l | tr -d ' ')"
  generated_count="$(find "$gen_rust" -type f -name 'server.rs' | wc -l | tr -d ' ')"
  if ! run_parity_check; then
    parity_failed=1
  fi
  if [[ $parity_failed -ne 0 ]]; then
    echo "::error::regeneration did not resolve the drift above" >&2
    remedy
    exit "$EXIT_STALE"
  fi
fi

echo "Voxie contracts match voxie/api ($service_count services, $generated_count generated servers compared)."
exit "$EXIT_OK"
