# Code signing policy

Free code signing provided by [SignPath.io](https://about.signpath.io), certificate by [SignPath Foundation](https://signpath.org).

Status: applied for. Releases up to v0.2.0 are not signed yet.

## What is signed

Only binaries built from this repository by its GitHub Actions release workflow (`.github/workflows/release.yml`) on GitHub-hosted runners: `aru.exe` and the `Aru_<version>_x64-setup.exe` installer published on [Releases](https://github.com/aryamthecodebreaker/aru/releases). Nothing built on a personal machine is signed.

## Team roles

| Role | Members |
|---|---|
| Committers and reviewers | [aryamthecodebreaker](https://github.com/aryamthecodebreaker) |
| Approvers | [aryamthecodebreaker](https://github.com/aryamthecodebreaker) |

Every signing request is approved by hand in SignPath. Every team member uses multi-factor authentication for GitHub and SignPath. Changes from contributors outside the team are reviewed before they are merged.

## Privacy

See the [privacy policy](PRIVACY.md). Aru sends no data to the project or its authors. It connects only to the services you set up (your mail provider, your calendar link, and Open-Meteo for weather).
