#!/usr/bin/env bash
# Builds the generated guide catalogue (gitignored) when it is missing or older
# than anything under content/. Directories count, so a deleted topic is seen.
set -euo pipefail

package="$(cd "$(dirname "$0")/../../packages/guide" && pwd)"
topics="$package/src/generated/topics.ts"
content="$package/content"

if [[ -f "$topics" ]]; then
  if [[ ! -d "$content" || -z "$(find "$content" -newer "$topics")" ]]; then
    exit 0
  fi
fi

echo "Building the guide catalogue..." >&2
node --experimental-strip-types "$package/scripts/build.ts"
