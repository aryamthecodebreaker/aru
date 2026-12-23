# Code signing policy

Status: releases are not code-signed yet. We plan to use the free signing that [SignPath Foundation](https://signpath.org) offers open-source projects, and this page is the policy we'll follow. Until then, every release lists SHA-256 checksums, and Aru's own updates carry a signature that Aru checks before installing.

## What will be signed

Only binaries built from this repository by its GitHub Actions release workflow (`.github/workflows/release.yml`) on GitHub-hosted runners: `aru.exe` and the `Aru_<version>_x64-setup.exe` installer published on [Releases](https://github.com/aryamthecodebreaker/aru/releases). Nothing built on a personal machine will be signed.

## Team roles

| Role | Members |
|---|---|
| Committers and reviewers | [aryamthecodebreaker](https://github.com/aryamthecodebreaker) |
| Approvers | [aryamthecodebreaker](https://github.com/aryamthecodebreaker) |

Every signing request will be approved by hand in SignPath. Every team member uses multi-factor authentication for GitHub and SignPath. Changes from contributors outside the team are reviewed before they are merged.

## Privacy

See the [privacy policy](PRIVACY.md). Aru sends no data to the project or its authors. It connects only to the services behind the features you use, all listed there.
