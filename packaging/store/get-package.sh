#!/usr/bin/env bash
# Gets a release's Store package, made by the same Release run that published it,
# and its notes. $TAG picks the release; empty means the latest.
set -euo pipefail
repo="repos/$GITHUB_REPOSITORY"
tag="${TAG:-$(gh api "$repo/releases/latest" -q .tag_name)}"
[[ "$tag" =~ ^v[0-9]+\.[0-9]+\.[0-9]+$ ]] || { echo "::error::Not a stable release: $tag"; exit 1; }
gh api "$repo/releases/tags/$tag" -q .html_url
sha=$(gh api "$repo/commits/$tag" -q .sha)
run=$(gh api "$repo/actions/workflows/release.yml/runs?head_sha=$sha&status=success&per_page=50" -q '[.workflow_runs[] | select(.head_sha == "'"$sha"'")] | sort_by(.event == "workflow_dispatch") | .[0].id // empty')
[ -n "$run" ] || { echo "::error::No finished Release run for $tag"; exit 1; }
gh run download "$run" --repo "$GITHUB_REPOSITORY" --name store-package --dir "$RUNNER_TEMP/store"
msix="$RUNNER_TEMP/store/Aru_${tag#v}_x64.msix"
[ -f "$msix" ] || { echo "::error::$tag has no Store package"; ls "$RUNNER_TEMP/store"; exit 1; }
gh api "$repo/contents/docs/releases/$tag.md?ref=$sha" -H "Accept: application/vnd.github.raw" > "$RUNNER_TEMP/notes.md"
echo "msix=$msix" >> "$GITHUB_OUTPUT"
