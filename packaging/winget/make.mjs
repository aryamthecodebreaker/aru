// Writes the three winget manifest files for a published Aru release.
//
//   node packaging/winget/make.mjs [version] [outDir]
//
// With no version it uses the latest release. Submit the folder it prints with
// `wingetcreate submit <folder>` (see README.md next to this file).
import { mkdirSync, writeFileSync } from "node:fs";
import { join } from "node:path";

const REPO = "aryamthecodebreaker/aru";
const ID = "aryamthecodebreaker.Aru";
const SCHEMA = "1.10.0";

async function get(url) {
  const res = await fetch(url);
  if (!res.ok) throw new Error(`${url}: HTTP ${res.status}`);
  return res;
}

// releases/latest redirects to releases/tag/vX.Y.Z, so no API call is needed.
const version = process.argv[2]?.replace(/^v/, "")
  ?? (await get(`https://github.com/${REPO}/releases/latest`)).url.split("/v").pop();
if (!/^\d+\.\d+\.\d+$/.test(version)) throw new Error(`not a stable version: ${version}`);

const base = `https://github.com/${REPO}/releases/download/v${version}`;
const setup = `Aru_${version}_x64-setup.exe`;
const sums = await (await get(`${base}/SHA256SUMS.txt`)).text();
const sha = sums.split("\n").map((l) => l.trim().split(/\s+/)).find(([, name]) => name === setup)?.[0];
if (!sha) throw new Error(`${setup} is not in SHA256SUMS.txt`);

const file = (type, body) =>
  `# yaml-language-server: $schema=https://aka.ms/winget-manifest.${type}.${SCHEMA}.schema.json\n\n` +
  `PackageIdentifier: ${ID}\nPackageVersion: ${version}\n${body.trim()}\nManifestType: ${type}\nManifestVersion: ${SCHEMA}\n`;

const files = {
  [`${ID}.yaml`]: file("version", "DefaultLocale: en-US"),
  [`${ID}.installer.yaml`]: file("installer", `
InstallerType: nullsoft
Scope: user
MinimumOSVersion: 10.0.17763.0
UpgradeBehavior: install
ProductCode: Aru
Installers:
- Architecture: x64
  InstallerUrl: ${base}/${setup}
  InstallerSha256: ${sha.toUpperCase()}`),
  [`${ID}.locale.en-US.yaml`]: file("defaultLocale", `
PackageLocale: en-US
Publisher: aru
PublisherUrl: https://github.com/aryamthecodebreaker
PublisherSupportUrl: https://github.com/${REPO}/issues
PackageName: Aru
PackageUrl: https://tryaru.app
License: MIT
LicenseUrl: https://github.com/${REPO}/blob/main/LICENSE
PrivacyUrl: https://github.com/${REPO}/blob/main/PRIVACY.md
ShortDescription: A notch for the top of your screen that shows your Claude Code and Codex sessions, mail, calendar, money and music.
Description: Aru is a free, open-source notch for Windows. It shows every live Claude Code and Codex session and lets you allow or deny Claude Code's permission requests, next to your mail, calendar, money, AI limits, timers and music. There is no Aru account and no telemetry.
Moniker: aru
Tags:
- ai-agents
- calendar
- claude-code
- codex
- email
- notch
- productivity
ReleaseNotesUrl: https://github.com/${REPO}/releases/tag/v${version}`),
};

const out = join(process.argv[3] ?? "winget-manifests", version);
mkdirSync(out, { recursive: true });
for (const [name, text] of Object.entries(files)) writeFileSync(join(out, name), text);
console.log(out);
