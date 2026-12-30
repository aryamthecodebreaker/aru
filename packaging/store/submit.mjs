// Sends the newest release to the Microsoft Store, so nobody uploads it by hand.
//
//   node packaging/store/submit.mjs <action> <package.msix> <notes.md>
//
//   offline  only read the package and the notes; needs no secrets
//   check    look at the Store and say what would happen; changes nothing
//   draft    make the submission and upload the package, then throw it away
//   hold     submit; once it passes, it waits for "Publish now" in Partner Center
//   publish  submit; once it passes, it goes public by itself
//
// Runs from .github/workflows/store-submit.yml with STORE_TENANT_ID,
// STORE_CLIENT_ID and STORE_CLIENT_SECRET (packaging/store/listing.md says where
// they come from). STORE_REPLACE=true also removes a submission that failed, or
// that somebody began by hand.
//
// Microsoft's rules for this API:
// https://learn.microsoft.com/windows/uwp/monetize/manage-app-submissions
import { execFileSync } from "node:child_process";
import { appendFileSync, mkdtempSync, readFileSync, rmSync } from "node:fs";
import { tmpdir } from "node:os";
import { basename, dirname, join, resolve } from "node:path";
import { fileURLToPath } from "node:url";

const PRODUCT = "9PJCL7JTPXL7";
const IDENTITY = "aryamthecodebreaker.Aru";
const NOTES_LIMIT = 1500;
const FAILED = ["CommitFailed", "PreProcessingFailed", "CertificationFailed", "PublishFailed", "ReleaseFailed", "Canceled"];

/** The release notes as the Store shows them: plain text, Windows only. */
export function storeNotes(markdown) {
  const items = markdown
    .split(/\r?\n(?=- )|\r?\n\r?\n/)
    .map((s) => s.trim())
    .filter((s) => s.startsWith("- "))
    .filter((s) => !/^- \*\*(On )?(Mac|macOS|Linux|Mac and Linux|Linux and Mac)\b[^*]*\*\*/i.test(s))
    .map((s) => s
      .replace(/\s*\r?\n\s*/g, " ")
      .replace(/^- \*\*Windows:\*\*\s*/, "- ")
      .replace(/ On (Linux|Mac|Mac and Linux) this needs [^.]*\./g, "")
      .replace(/!?\[([^\]]*)\]\([^)]*\)/g, "$1")
      .replace(/\*\*|`/g, ""));
  let out = "";
  for (const item of items) {
    const next = out ? `${out}\n${item}` : item;
    if (next.length > NOTES_LIMIT) break;
    out = next;
  }
  return out;
}

export function compareVersions(a, b) {
  const [x, y] = [a, b].map((v) => v.split(".").map(Number));
  for (let i = 0; i < 4; i++) if ((x[i] ?? 0) !== (y[i] ?? 0)) return (x[i] ?? 0) - (y[i] ?? 0);
  return 0;
}

const kept = (sub) => (sub?.applicationPackages ?? []).filter((p) => p.fileStatus !== "PendingDelete");

/** The newest package version in a submission. One still to be read by the Store has only its file name. */
export function versionOf(sub) {
  const all = kept(sub).map((p) => p.version || storeVersion(p.fileName)).filter(Boolean);
  return all.sort(compareVersions).at(-1) ?? null;
}

/** Aru_0.3.48_x64.msix is 1.3.48.0 in the Store (see make-msix.ps1). */
function storeVersion(fileName) {
  const m = /^Aru_(\d+)\.(\d+\.\d+)_x64\.msix$/.exec(fileName ?? "");
  return m && `${Number(m[1]) + 1}.${m[2]}.0`;
}

/**
 * What to do, given the public submission, the one in progress (or null) and
 * our version. Never disturbs one Microsoft is checking: starting again would
 * put a frequent releaser at the back of the queue each time.
 */
export function decide({ published, pending, version, replace = false }) {
  const live = versionOf(published);
  if (live && compareVersions(live, version) >= 0) return { do: "nothing", why: `the Store already has ${live}` };
  if (!pending) return { do: "submit", why: `the Store has ${live ?? "no version"}` };

  const theirs = versionOf(pending);
  const older = theirs && compareVersions(theirs, version) < 0;
  if (pending.status === "PendingCommit") {
    // Ours has a package it never finished sending. Anything else was begun in Partner Center.
    const ours = kept(pending).some((p) => p.fileStatus === "PendingUpload" && storeVersion(p.fileName));
    if (ours || replace) return { do: "replace", why: "an earlier try didn't finish" };
    return { do: "stop", why: "somebody began a submission in Partner Center. Send or delete it there, or run this with 'replace'" };
  }
  if (FAILED.includes(pending.status)) {
    if (older || replace) return { do: "replace", why: `${theirs} ended as ${pending.status}` };
    return { do: "stop", why: `${theirs} ended as ${pending.status}` };
  }
  return { do: "wait", why: `${theirs} is still on its way (${pending.status})` };
}

/** The new submission starts as a copy of the public one; only these things change. */
export function fillIn(sub, { file, notes, mode }) {
  if (!sub.listings || !Object.keys(sub.listings).length) throw new Error("the Store sent a submission without a listing");
  return {
    ...sub,
    targetPublishMode: mode === "publish" ? "Immediate" : "Manual",
    applicationPackages: [
      ...sub.applicationPackages.map((p) => ({ ...p, fileStatus: "PendingDelete" })),
      { fileName: file, fileStatus: "PendingUpload", minimumDirectXVersion: "None", minimumSystemRam: "None" },
    ],
    listings: Object.fromEntries(Object.entries(sub.listings).map(([lang, l]) => [
      lang, { ...l, baseListing: { ...l.baseListing, releaseNotes: notes } },
    ])),
  };
}

const problems = (sub) => {
  const d = sub?.statusDetails ?? {};
  return [
    ...(d.errors ?? []).map((e) => `${e.code}: ${e.details}`),
    ...(d.certificationReports ?? []).map((r) => `report: ${r.reportUrl}`),
  ].join("\n");
};

export async function run({
  action, version, file, notes, zip, keys, replace = false, say = console.log,
  login = "https://login.microsoftonline.com", api = "https://manage.devcenter.microsoft.com", pause = 30_000, tries = 60,
}) {
  const sleep = (ms) => new Promise((r) => setTimeout(r, ms));
  const signIn = await fetch(`${login}/${encodeURIComponent(keys.tenant)}/oauth2/token`, {
    method: "POST",
    body: new URLSearchParams({ grant_type: "client_credentials", client_id: keys.client, client_secret: keys.secret, resource: "https://manage.devcenter.microsoft.com" }),
  });
  const answer = await signIn.json().catch(() => ({}));
  if (!answer.access_token) {
    // AADSTS7000222 is a key past its date, AADSTS7000215 a wrong one.
    throw new Error(`Microsoft refused the sign-in (${signIn.status}): ${String(answer.error_description ?? answer.error ?? "").split(/\r?\n/)[0]}`);
  }

  const app = `${api}/v1.0/my/applications/${PRODUCT}`;
  // Only reading is tried again: a second POST could make a second submission.
  async function call(method, url, body) {
    for (let n = 1; ; n++) {
      const res = await fetch(url, {
        method,
        headers: { Authorization: `Bearer ${answer.access_token}`, ...(body ? { "Content-Type": "application/json" } : {}) },
        body: body && JSON.stringify(body),
      });
      const text = await res.text();
      if (res.ok) return text ? JSON.parse(text) : null;
      if (method === "GET" && n < 4 && (res.status === 429 || res.status >= 500)) { await sleep(pause / 3); continue; }
      throw new Error(`${method} ${url.slice(api.length)}: HTTP ${res.status} ${text.slice(0, 600)}`);
    }
  }
  const one = (id) => `${app}/submissions/${id}`;
  const read = async (s) => (s?.id ? await call("GET", one(s.id)) : null);

  const info = await call("GET", app);
  const published = await read(info.lastPublishedApplicationSubmission);
  const pending = await read(info.pendingApplicationSubmission);
  const next = decide({ published, pending, version, replace });
  say(`Newest release in the Store's numbers: ${version}. Next: ${next.do}, because ${next.why}.`);
  if (next.do === "stop") throw new Error([next.why, problems(pending)].filter(Boolean).join("\n"));
  if (action === "check" || next.do === "wait") return next.do;
  // A draft is only a rehearsal, so it's worth doing when the Store is up to date too.
  if (action === "draft" ? pending : next.do === "nothing") return next.do;

  if (next.do === "replace") await call("DELETE", one(pending.id));
  const made = await call("POST", `${app}/submissions`);
  try {
    const sub = await call("PUT", one(made.id), fillIn(made, { file, notes, mode: action }));
    // The address comes with a bare "+" in its signature, which would be read as a space.
    const up = await fetch((sub.fileUploadUrl ?? made.fileUploadUrl).replaceAll("+", "%2B"), {
      method: "PUT", headers: { "x-ms-blob-type": "BlockBlob", "Content-Type": "application/zip" }, body: zip,
    });
    if (!up.ok) throw new Error(`uploading the package: HTTP ${up.status}`);
    if (action === "draft") {
      await call("DELETE", one(made.id));
      say("Rehearsal done: made, filled in, uploaded and thrown away again.");
      return "draft";
    }
    await call("POST", `${one(made.id)}/commit`);
  } catch (e) {
    // Nothing was sent, so leave nothing behind that blocks the next try.
    await call("DELETE", one(made.id)).catch(() => say("The unfinished submission couldn't be removed."));
    throw e;
  }

  for (let n = 0; n < tries; n++) {
    await sleep(pause);
    const now = await call("GET", `${one(made.id)}/status`);
    if (FAILED.includes(now.status)) throw new Error(`the Store refused ${version} (${now.status})\n${problems(now)}`);
    if (now.status !== "CommitStarted" && now.status !== "PendingCommit") {
      say(`${version} is with Microsoft (${now.status}). ${action === "publish" ? "It goes public by itself once it passes." : "Once it passes, press Publish now in Partner Center."}`);
      return "submitted";
    }
  }
  throw new Error("the Store took the submission but didn't start on it; look at it in Partner Center");
}

async function main() {
  const [action, msix, notesFile] = process.argv.slice(2);
  if (!["offline", "check", "draft", "hold", "publish"].includes(action) || !msix || !notesFile) throw new Error("usage: submit.mjs offline|check|draft|hold|publish <package.msix> <notes.md>");
  const file = basename(msix);
  const version = storeVersion(file);
  if (!version) throw new Error(`not a package of a stable Aru: ${file}`);
  const manifest = execFileSync("unzip", ["-p", msix, "AppxManifest.xml"], { encoding: "utf8" });
  const tag = /<Identity\b[^>]*>/.exec(manifest)?.[0] ?? "";
  if (!tag.includes(`Name="${IDENTITY}"`) || !tag.includes(`Version="${version}"`)) throw new Error(`${file} isn't Aru ${version}: ${tag}`);
  const notes = storeNotes(readFileSync(notesFile, "utf8"));
  if (!notes) throw new Error("the release notes have nothing for Windows");
  console.log(`What's new, as the Store will show it:\n${notes}\n`);
  if (action === "offline") return console.log(`${file} is Aru ${version}.`);

  const dir = mkdtempSync(join(tmpdir(), "store-"));
  try {
    execFileSync("zip", ["-q", "-0", join(dir, "submission.zip"), file], { cwd: dirname(resolve(msix)) });
    await run({
      action, version, file, notes, zip: readFileSync(join(dir, "submission.zip")), replace: process.env.STORE_REPLACE === "true",
      keys: { tenant: process.env.STORE_TENANT_ID, client: process.env.STORE_CLIENT_ID, secret: process.env.STORE_CLIENT_SECRET },
      say(line) {
        console.log(line);
        if (process.env.GITHUB_STEP_SUMMARY) appendFileSync(process.env.GITHUB_STEP_SUMMARY, `${line}\n\n`);
      },
    });
  } finally {
    rmSync(dir, { recursive: true, force: true });
  }
}

if (process.argv[1] && resolve(process.argv[1]) === fileURLToPath(import.meta.url)) {
  main().catch((e) => {
    console.error(`::error::${e.message.replaceAll("%", "%25").replaceAll("\n", "%0A")}`);
    process.exit(1);
  });
}
