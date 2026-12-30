// node --test packaging/store/submit.test.mjs
// A pretend Partner Center, so every way a submission can go is tried without
// touching the real one.
import assert from "node:assert/strict";
import { createServer } from "node:http";
import { test } from "node:test";
import { compareVersions, decide, run, storeNotes } from "./submit.mjs";

const pkg = (v, fileStatus = "Uploaded") => ({ fileName: `Aru_${v}_x64.msix`, fileStatus, version: fileStatus === "PendingUpload" ? "" : `1${v.slice(1)}.0`, id: v });
const sub = (id, v, status, extra = {}) => ({
  id, status, targetPublishMode: "Manual", applicationPackages: [pkg(v)], pricing: { priceId: "Free" },
  listings: { "en-us": { baseListing: { title: "Aru", description: "d", releaseNotes: "old" }, platformOverrides: {} } }, ...extra,
});

async function store({ pending = null, live = "0.3.46", statuses = ["CommitStarted", "PreProcessing"], refuse = {}, details, secret = "right" } = {}) {
  const state = { log: [], subs: { 1: sub("1", live, "Published") }, pending, uploaded: null, uploadUrl: null };
  if (pending) state.subs[pending.id] = pending;
  const server = createServer(async (req, res) => {
    const chunks = [];
    for await (const c of req) chunks.push(c);
    const body = Buffer.concat(chunks);
    const send = (code, data) => { res.writeHead(code, { "Content-Type": "application/json" }); res.end(data === undefined ? "" : JSON.stringify(data)); };
    const base = `http://127.0.0.1:${server.address().port}`;
    const path = req.url.replace("/v1.0/my/applications/9PJCL7JTPXL7", "");
    if (req.url.endsWith("/oauth2/token")) {
      const p = new URLSearchParams(body.toString());
      return p.get("client_secret") === secret ? send(200, { access_token: "t" }) : send(401, { error_description: "AADSTS7000215: Invalid client secret.\r\nTrace" });
    }
    state.log.push(`${req.method} ${path.split("?")[0]}`);
    const no = refuse[`${req.method} ${path.split("?")[0]}`];
    if (no?.length) return send(no.shift(), { message: "no" });
    if (path.startsWith("/upload")) { state.uploaded = body; state.uploadUrl = req.url; res.writeHead(201); return res.end(); }
    if (req.headers.authorization !== "Bearer t") return send(401, {});
    if (path === "") return send(200, { lastPublishedApplicationSubmission: { id: "1" }, ...(state.pending ? { pendingApplicationSubmission: { id: state.pending.id } } : {}) });
    if (path === "/submissions") {
      if (state.pending) return send(409, { message: "there is one already" });
      state.pending = { ...structuredClone(state.subs[1]), id: "9", status: "PendingCommit", fileUploadUrl: `${base}/upload?sig=a+b%3D` };
      state.subs[9] = state.pending;
      return send(201, state.pending);
    }
    const [, , id, what] = path.split("/");
    if (what === "commit") { state.committed = true; return send(202, { status: "CommitStarted" }); }
    if (what === "status") return send(200, { status: statuses.length > 1 ? statuses.shift() : statuses[0], statusDetails: details });
    if (req.method === "DELETE") { state.pending = null; delete state.subs[id]; return send(204); }
    if (req.method === "PUT") { state.put = JSON.parse(body); Object.assign(state.subs[id], state.put); }
    return send(200, state.subs[id]);
  });
  await new Promise((r) => server.listen(0, "127.0.0.1", r));
  const at = `http://127.0.0.1:${server.address().port}`;
  const go = (opts = {}) => run({
    action: "publish", version: "1.3.48.0", file: "Aru_0.3.48_x64.msix", notes: "- New", zip: Buffer.from("zip"),
    keys: { tenant: "x", client: "y", secret: "right" }, login: at, api: at, pause: 3, tries: 5, say() {}, ...opts,
  }).finally(() => server.close());
  return { state, go };
}
const writes = (s) => s.log.filter((l) => !l.startsWith("GET"));

test("a new version is submitted, with only its package, notes and publish mode changed", async () => {
  const { state, go } = await store();
  assert.equal(await go(), "submitted");
  assert.deepEqual(writes(state), ["POST /submissions", "PUT /submissions/9", "PUT /upload", "POST /submissions/9/commit"]);
  assert.equal(state.put.targetPublishMode, "Immediate");
  assert.deepEqual(state.put.applicationPackages.map((p) => [p.fileName, p.fileStatus]), [["Aru_0.3.46_x64.msix", "PendingDelete"], ["Aru_0.3.48_x64.msix", "PendingUpload"]]);
  assert.deepEqual(state.put.listings["en-us"].baseListing, { title: "Aru", description: "d", releaseNotes: "- New" });
  assert.deepEqual(state.put.pricing, { priceId: "Free" });
  assert.equal(state.uploaded.toString(), "zip");
  assert.match(state.uploadUrl, /sig=a%2Bb%3D/);
});

test("hold waits for Publish now", async () => {
  const { state, go } = await store();
  await go({ action: "hold" });
  assert.equal(state.put.targetPublishMode, "Manual");
});

test("check changes nothing", async () => {
  const { state, go } = await store();
  assert.equal(await go({ action: "check" }), "submit");
  assert.deepEqual(writes(state), []);
});

test("a rehearsal is never sent, and is gone afterwards, even when the Store is up to date", async () => {
  for (const live of ["0.3.46", "0.3.48"]) {
    const { state, go } = await store({ live });
    assert.equal(await go({ action: "draft" }), "draft");
    assert.equal(state.committed, undefined);
    assert.equal(state.pending, null);
  }
});

test("a rehearsal leaves any submission in progress alone", async () => {
  const { state, go } = await store({ live: "0.3.48", pending: sub("5", "0.3.48", "PendingCommit") });
  await go({ action: "draft" });
  assert.deepEqual(writes(state), []);
});

test("nothing happens when the Store is up to date, or Microsoft is still checking", async () => {
  for (const s of [{ live: "0.3.48" }, { pending: sub("5", "0.3.47", "Certification") }, { pending: sub("5", "0.3.47", "PendingPublication") }]) {
    const { state, go } = await store(s);
    assert.ok(["nothing", "wait"].includes(await go()));
    assert.deepEqual(writes(state), []);
  }
});

test("a refused older version makes way; a refused same version stops with the reason", async () => {
  const a = await store({ pending: sub("5", "0.3.47", "CertificationFailed") });
  assert.equal(await a.go(), "submitted");
  assert.equal(writes(a.state)[0], "DELETE /submissions/5");
  const failed = sub("5", "0.3.48", "CertificationFailed", { statusDetails: { certificationReports: [{ reportUrl: "https://report" }] } });
  const b = await store({ pending: failed });
  await assert.rejects(b.go(), /CertificationFailed[^]*https:\/\/report/);
  assert.deepEqual(writes(b.state), []);
});

test("somebody's own draft is kept unless asked; our unfinished one is replaced", () => {
  const published = sub("1", "0.3.46", "Published");
  const version = "1.3.48.0";
  const theirs = sub("5", "0.3.46", "PendingCommit");
  assert.equal(decide({ published, pending: theirs, version }).do, "stop");
  assert.equal(decide({ published, pending: theirs, version, replace: true }).do, "replace");
  const ours = sub("5", "0.3.46", "PendingCommit", { applicationPackages: [pkg("0.3.46", "PendingDelete"), pkg("0.3.48", "PendingUpload")] });
  assert.equal(decide({ published, pending: ours, version }).do, "replace");
});

test("a failed upload leaves nothing behind", async () => {
  const { state, go } = await store({ refuse: { "PUT /upload": [403] } });
  await assert.rejects(go(), /HTTP 403/);
  assert.equal(state.pending, null);
  assert.equal(state.committed, undefined);
});

test("the Store's own reason is shown when it refuses the package", async () => {
  const { go } = await store({ statuses: ["CommitStarted", "CommitFailed"], details: { errors: [{ code: "PackageValidationFailed", details: "bad package" }] } });
  await assert.rejects(go(), /PackageValidationFailed: bad package/);
});

test("reading is tried again after a hiccup, making a submission isn't", async () => {
  const a = await store({ refuse: { "GET ": [503] } });
  assert.equal(await a.go(), "submitted");
  const b = await store({ refuse: { "POST /submissions": [503] } });
  await assert.rejects(b.go(), /HTTP 503/);
  assert.equal(writes(b.state).length, 1);
});

test("a wrong or old key is named, and never printed", async () => {
  const { go } = await store();
  await assert.rejects(go({ keys: { tenant: "x", client: "y", secret: "hunter2" } }), (e) => /AADSTS7000215/.test(e.message) && !/hunter2/.test(e.message));
});

test("versions compare as numbers", () => {
  assert.ok(compareVersions("1.3.100.0", "1.3.48.0") > 0);
  assert.ok(compareVersions("1.4.0.0", "1.3.48.0") > 0);
});

test("the Store's notes are plain, for Windows, and fit", () => {
  const notes = storeNotes(`# Title

- **Search.** Type \`words\`. On Linux this needs X11.
- **Windows:** **No film.** [Tell us](https://x.y).
- **Mac:** gone.
- **On Linux**, gone.

New here? [0.3.45](v0.3.45.md) brought Dot.
`);
  assert.equal(notes, "- Search. Type words.\n- No film. Tell us.");
  const long = storeNotes(Array.from({ length: 40 }, (_, i) => `- **Thing ${i}** ${"x".repeat(80)}.`).join("\n"));
  assert.ok(long.length <= 1500 && long.endsWith("."));
});
