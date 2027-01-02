#!/usr/bin/env bash
# Looks for binaries that release.yml has built already from the same source,
# on the release branch chore/release-<version>, so a tag does not build them
# again (D-319). Used by release.yml; run it in the checkout to release.
#
#   GH_TOKEN=... scripts/ci/find-build.sh <version> <owner/repo>
#
# Writes run_id=<id> to $GITHUB_OUTPUT (stdout without it); empty means:
# build. Never fails the release. A run counts only when
#   - a push to the release branch of this repository started it. Such a run
#     takes its workflow file from the pushed commit; a pull request or a fork
#     cannot start one;
#   - its commit has the same Git tree as this checkout: every file is equal,
#     the workflow and the build scripts included;
#   - it succeeded, and its binaries have not expired.
# A matching run that is still going is waited for: it ends before a new build.
#
# Env: FORGE_FIND_BUILD_WAIT  seconds to wait at most (default 2700).
set -euo pipefail

version=${1:?usage: find-build.sh <version> <owner/repo>}
repo=${2:?usage: find-build.sh <version> <owner/repo>}
branch="chore/release-$version"
deadline=$((SECONDS + ${FORGE_FIND_BUILD_WAIT:-2700}))
tree=$(git rev-parse 'HEAD^{tree}')

finish() {
  echo "$2"
  echo "run_id=$1" >> "${GITHUB_OUTPUT:-/dev/stdout}"
  exit 0
}

# "<run id> <commit>" of the newest usable run, or nothing.
find_run() {
  local runs id sha
  runs=$(gh api -X GET "repos/$repo/actions/workflows/release.yml/runs" \
    -f branch="$branch" -f event=push -F per_page=30 \
    --jq ".workflow_runs[]
      | select(.head_repository.full_name == \"$repo\")
      | select(.status != \"completed\" or .conclusion == \"success\")
      | \"\(.id) \(.head_sha)\"") || return 1

  while read -r id sha; do
    [ -n "$id" ] || continue

    if [ "$(gh api "repos/$repo/git/commits/$sha" --jq .tree.sha)" = "$tree" ]; then
      echo "$id $sha"
      return 0
    fi
  done <<< "$runs"
}

found=$(find_run) || finish "" "::warning::could not list the builds of $branch - building"
[ -n "$found" ] || finish "" "::notice::no build of this exact source on $branch - building"
read -r id sha <<< "$found"

while :; do
  # A failed request counts as "not finished"; the deadline ends the wait.
  state=$(gh api "repos/$repo/actions/runs/$id" --jq '"\(.status) \(.conclusion)"' || echo unknown)

  case "$state" in
    "completed success") break ;;
    completed*) finish "" "::warning::run $id on $branch ended as '${state#completed }' - building" ;;
  esac

  [ "$SECONDS" -lt "$deadline" ] || finish "" "::warning::run $id on $branch did not finish in time - building"
  echo "Run $id is building this source ($state), waiting"
  sleep 20
done

# One bin-* artifact per build job of the matrix.
want=$(grep -o '"group":"' .github/workflows/release.yml | wc -l)
have=$(gh api "repos/$repo/actions/runs/$id/artifacts?per_page=100" \
  --jq '[.artifacts[] | select((.name | startswith("bin-")) and (.expired | not)) | .name] | unique | length') || have=0
[ "$have" = "$want" ] || finish "" "::warning::run $id on $branch has $have of $want binary artifacts left - building"

finish "$id" "::notice::using the binaries that run $id built from the same source ($branch, $sha)"
