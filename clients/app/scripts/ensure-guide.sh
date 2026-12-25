#!/usr/bin/env bash
# Builds the generated guide catalogue (gitignored) for steps that do not run
# Vite, such as tsc. The build is quick, so it always runs.
set -euo pipefail

package="$(cd "$(dirname "$0")/../../packages/guide" && pwd)"
exec node --experimental-strip-types "$package/scripts/build.ts"
