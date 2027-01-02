// Browser checks against demo mode (dev/demo/mock.ts): clicks through every
// notch panel and main-window section with a fixed clock and records
// commands the mock can't answer, page errors and screenshots.
//
//   npx vite --port 1420 &           (or: npm run demo)
//   node scripts/demo-check.mjs      [--url http://localhost:1420] [--out demo-check] [--loose]
//
// --only I01,T0: just the checks whose ID contains one of those.
// --jobs 4: the same checks, shared between that many browsers at once.
// --loose: warn about unknown commands instead of failing (for exploring).
// Exit code 1 on any unknown command, page error or failed scenario.
import { existsSync, mkdirSync, readFileSync, rmSync, writeFileSync } from "node:fs";
import { createRequire } from "node:module";

// Playwright isn't an app dependency: CI installs it for this job; locally a
// global install works too (NODE_PATH).
const { chromium } = await import("playwright").catch(() => createRequire(import.meta.url)("playwright"));

const arg = (k, d) => {
  const i = process.argv.indexOf(k);
  return i > 0 ? process.argv[i + 1] : d;
};
const BASE = arg("--url", "http://localhost:1420");
const OUT = arg("--out", "demo-check");
const ONLY = arg("--only", "");
const LOOSE = process.argv.includes("--loose");
const JOBS = Number(arg("--jobs", "1"));
// Most of a run is waiting, so the parts of a shared run hardly slow each
// other down: each is this script again, with --part.
if (JOBS > 1) {
  const { spawn } = await import("node:child_process");
  mkdirSync(OUT, { recursive: true });
  // A dev server that has just started builds each page on its first visit and
  // reloads it when it finds more to build. Get that over with in one browser.
  const first = await chromium.launch();
  for (const q of ["w=notch", ""]) {
    const page = await first.newPage();
    await page.goto(`${BASE}/dev/demo/?${q}`, { waitUntil: "networkidle" });
    await page.locator(q ? ".pill-led, .hang" : "nav.rail").first().waitFor();
    await page.waitForTimeout(2000);
  }
  await first.close();
  const parts = [...Array(JOBS).keys()];
  const codes = await Promise.all(parts.map((i) => new Promise((done) => spawn(process.execPath, [...process.argv.slice(1).filter((a, n, all) => a !== "--jobs" && all[n - 1] !== "--jobs"), "--part", `${i}/${JOBS}`], { stdio: "inherit" }).on("exit", (c) => done(c ?? 1)))));
  const files = parts.map((i) => `${OUT}/results-${i}.json`).filter((f) => existsSync(f));
  const read = files.map((f) => JSON.parse(readFileSync(f, "utf8")));
  for (const f of files) rmSync(f);
  const results = read.flatMap((r) => r.results);
  writeFileSync(`${OUT}/results.json`, JSON.stringify({ clock: read[0]?.clock, results }, null, 2));
  const failed = results.filter((r) => r.ok === false);
  console.log(`\nAll parts: ${results.filter((r) => r.ok === true).length}/${results.length} passed${failed.map((r) => `\nFAIL  ${r.id}  ${r.detail}`).join("")}`);
  if (!results.length) console.log(`no check matches "${ONLY}"`);
  process.exit(codes.some(Boolean) || !results.length ? 1 : 0);
}
const [PART, PARTS] = arg("--part", "0/1").split("/").map(Number);
let turn = -1;
/** Is this check wanted, and is it this part's? A "-repeat" goes with the one before it. */
const mine = (id) => {
  if (!ONLY.split(",").some((o) => id.includes(o))) return false;
  if (!id.endsWith("-repeat")) turn++;
  return turn % PARTS === PART;
};
// A fixed, ordinary weekday afternoon so every run renders the same board.
const CLOCK = new Date("2026-12-09T14:05:00");
mkdirSync(OUT, { recursive: true });

const results = [];
const record = (id, ok, detail = "") => {
  results.push({ id, ok, detail });
  console.log(`${ok === true ? "PASS" : ok === "gap" ? "GAP " : "FAIL"}  ${id}${detail ? `  ${detail}` : ""}`);
};

const browser = await chromium.launch();

async function open(query, viewport = { width: 1280, height: 800 }, os) {
  const ctx = await browser.newContext({ viewport, deviceScaleFactor: 1, ...(os && { userAgent: os.agent }) });
  if (os) await ctx.addInitScript((p) => Object.defineProperty(navigator, "platform", { get: () => p }), os.platform);
  const page = await ctx.newPage();
  await page.clock.install({ time: CLOCK });
  const errors = [];
  page.on("pageerror", (e) => errors.push(String(e.message ?? e)));
  page.on("console", (m) => {
    // The fixed clock above is itself a script, which an email's sandboxed
    // frame rightly refuses to run.
    // The made-up newsletter's tracking pixel is meant to be blocked.
    if (m.type() === "error" && !/Blocked script execution in 'about:srcdoc'|^Loading the image 'https:\/\/news\.example\.com\/open\.gif/.test(m.text())) errors.push(m.text());
  });
  const q = new URLSearchParams(query);
  if (!LOOSE) q.set("strict", "");
  await page.goto(`${BASE}/dev/demo/?${q.toString().replace(/=(&|$)/g, "$1")}`);
  // On a busy computer the notch can take longer than the wait below to listen.
  if (q.get("w") === "notch") await page.waitForFunction(() => window.__aruHears?.has("notch:hover"), null, { timeout: 15_000 });
  await page.waitForTimeout(800);
  return { page, ctx, errors };
}

async function unknownOf(page) {
  return page.evaluate(() => [...(window.__aruUnknown ?? [])]);
}

async function check(id, run, query = "", viewport, os) {
  if (!mine(id)) return;
  const { page, ctx, errors } = await open(query, viewport, os);
  let fail = "";
  try {
    fail = (await run(page)) || "";
  } catch (e) {
    fail = String(e.message ?? e).split("\n")[0];
  }
  const unk = await unknownOf(page).catch(() => []);
  const problems = [fail, unk.length ? `unknown commands: ${unk.join(", ")}` : "", errors.length ? `errors: ${[...new Set(errors)].slice(0, 3).join(" | ")}` : ""].filter(Boolean);
  record(id, problems.length ? false : true, problems.join("; "));
  await ctx.close();
}

// ---- notch: every panel, normal and narrow
async function boardPanels(page, shotPrefix) {
  await page.evaluate(() => window.__aruEmit("notch:hover", true));
  await page.waitForTimeout(500);
  await page.locator("button.apps-btn").click();
  const titles = await page.locator(".apps-grid .app-tile span").allInnerTexts();
  for (const t of titles) {
    await page.locator(".apps-grid .app-tile", { hasText: t }).first().click();
    await page.waitForTimeout(350);
    await page.screenshot({ path: `${OUT}/${shotPrefix}-${t.toLowerCase().replace(/[^a-z0-9]+/g, "-")}.png` });
    // Nothing on the board may stick out past the housing (it clips: 0.3.0
    // lost the right 32px of every panel when the bottom row outgrew the board).
    const out = await page.evaluate(() => {
      const sh = document.querySelector(".shell")?.getBoundingClientRect();
      if (!sh) return "";
      const el = [...document.querySelectorAll(".board > *, .board-head > *, .board-body > *")].find((e) => {
        const r = e.getBoundingClientRect();
        return r.width > 0 && (r.right > sh.right + 1 || r.left < sh.left - 1);
      });
      return el ? `${el.tagName.toLowerCase()}.${[...el.classList].join(".")}` : "";
    });
    if (out) return `${t}: ${out} sticks out past the board edge`;
    await page.locator("button.apps-btn").click();
  }
  return "";
}

await check("notch-panels", (p) => boardPanels(p, "notch"), "w=notch");
await check("notch-panels-narrow", (p) => boardPanels(p, "narrow"), "w=notch", { width: 900, height: 640 });
await check("notch-fresh", (p) => boardPanels(p, "fresh"), "w=notch&fresh");

async function openBoard(page, panel) {
  await page.evaluate(() => window.__aruEmit("notch:hover", true));
  await page.waitForTimeout(400);
  if (panel) {
    await page.locator("button.apps-btn").click();
    await page.locator(".apps-grid .app-tile", { hasText: panel }).first().click();
    await page.waitForTimeout(300);
  }
}

// ---- lyrics: nothing is asked for before "Turn on lyrics", then the words
// follow the song.
await check(
  "lyrics",
  async (page) => {
    await openBoard(page, "Now playing");
    await page.getByRole("switch", { name: "Show lyrics" }).click();
    if (await page.locator(".lyr-lines").count()) return "lyrics came on without asking";
    if (!/LRCLIB/.test(await page.locator(".lyr-note").innerText())) return "doesn't say where song names go";
    await page.screenshot({ path: `${OUT}/lyrics-ask.png` });
    await page.getByRole("button", { name: "Turn on lyrics" }).click();
    await page.clock.runFor(1000);
    const now = page.locator(".lyr-lines .now");
    const first = await now.innerText();
    const redraws = await page.evaluate(() => {
      window.__lyr = 0;
      window.__lines = new Set();
      const line = () => window.__lines.add(document.querySelector(".lyr-lines .now")?.textContent);
      line();
      new MutationObserver((m) => (line(), (window.__lyr += m.length))).observe(document.querySelector(".lyr"), { subtree: true, childList: true, attributes: true, characterData: true });
      return window.__lyr;
    });
    await page.clock.runFor(5000);
    if ((await now.count()) !== 1 || (await now.innerText()) === first) return `stuck on "${first}"`;
    const n = (await page.evaluate(() => window.__lyr)) - redraws;
    // On a busy computer the clock gets past a second line too.
    const lines = (await page.evaluate(() => window.__lines.size)) - 1;
    if (n > 6 * lines) return `${n} changes to the page for ${lines} new line(s)`;
    const over = await page.locator(".np").evaluate((e) => e.scrollHeight > e.clientHeight + 1 || e.scrollWidth > e.clientWidth + 1);
    await page.screenshot({ path: `${OUT}/lyrics.png` });
    return over ? "the player doesn't fit beside the lyrics" : "";
  },
  "w=notch",
);

// ---- Tools: every tool, as each system lists them
const SYSTEMS = {
  windows: { platform: "Win32", agent: "Mozilla/5.0 (Windows NT 10.0; Win64; x64) Chrome/140" },
  mac: { platform: "MacIntel", agent: "Mozilla/5.0 (Macintosh; Intel Mac OS X 10_15_7) AppleWebKit/605.1.15" },
  linux: { platform: "Linux x86_64", agent: "Mozilla/5.0 (X11; Linux x86_64) AppleWebKit/605.1.15" },
};
async function everyTool(page, os) {
  await openBoard(page, "Tools");
  const clipped = await page.locator(".tool-blurb").evaluateAll((all) => all.filter((b) => b.scrollHeight > b.clientHeight + 1).map((b) => b.textContent));
  if (clipped.length) return `text cut off on tiles: ${clipped.join(" | ")}`;
  const ids = await page.locator(".tool-tile:enabled").evaluateAll((all) => all.map((t) => t.dataset.tool));
  if (!ids.length) return "no tools listed";
  const bad = [];
  for (const id of ids) {
    await page.locator(`[data-tool="${id}"]`).click();
    await page.waitForTimeout(250);
    // Some tools run at once or jump to another panel: back to the grid.
    const body = page.locator(".tool-screen-body");
    if (!(await body.count())) {
      await page.evaluate(() => {
        window.__aruEmit("color:cancelled", null);
        window.__aruEmit("notch:command", false);
        window.__aruEmit("notch:hover", false);
      });
      await page.clock.runFor(2000);
      await openBoard(page, "Tools");
      continue;
    }
    await page.screenshot({ path: `${OUT}/tool-${os}-${id}.png` });
    if (await body.evaluate((b) => b.scrollWidth > b.clientWidth)) bad.push(`${id}: wider than the board`);
    if (await page.locator(".tool-screen > .notice:not(.info)").count()) bad.push(`${id}: opens with an error`);
    await page.keyboard.press("Escape");
    if (await body.count()) await page.keyboard.press("Escape");
    if (await body.count()) return `${id}: Esc doesn't go back`;
  }
  return bad.join("; ");
}
for (const [os, as] of Object.entries(SYSTEMS)) await check(`tools-${os}`, (p) => everyTool(p, os), "w=notch", undefined, as);

// A tip by the right edge, after another one there: it must not grow past the board.
async function tipsInside(page) {
  await openBoard(page, "Tools");
  await page.locator('[data-tool="window-layouts"]').click();
  for (const el of [page.locator('[title^="Aru v"]'), page.getByRole("button", { name: "Fill with open windows" })]) {
    await el.hover();
    await page.clock.runFor(600);
  }
  const at = await page.evaluate(() => {
    const [tip, board] = [".tip", ".shell"].map((s) => document.querySelector(s).getBoundingClientRect());
    return { shown: tip.width > 0, over: Math.round(tip.right - board.right) };
  });
  await page.screenshot({ path: `${OUT}/tip-edge.png` });
  if (!at.shown) return "no tip shown";
  return at.over < 0 ? "" : `tip sticks out ${at.over}px past the board`;
}
await check("tips-inside", tipsInside, "w=notch", { width: 840, height: 480 }, SYSTEMS.windows);

// The board closes when the pointer leaves it: what you typed must be there
// when it opens again.
await check(
  "tools-keep-work",
  async (page) => {
    await openBoard(page, "Tools");
    await page.locator('[data-tool="translate"]').click();
    await page.getByRole("textbox", { name: "Text to translate" }).fill("good morning");
    await page.locator("body").click({ position: { x: 5, y: 700 } });
    await page.evaluate(() => window.__aruEmit("notch:hover", false));
    await page.clock.runFor(2000);
    await page.locator(".tool-screen").waitFor({ state: "detached", timeout: 3000 });
    await openBoard(page, "Tools");
    if (!(await page.locator(".tool-screen").count())) await page.locator('[data-tool="translate"]').click();
    const text = await page.getByRole("textbox", { name: "Text to translate" }).inputValue();
    return text === "good morning" ? "" : `the text is gone (now "${text}")`;
  },
  "w=notch",
);

// ---- main window: every section
async function mainSections(page, shotPrefix) {
  const names = await page.locator("nav.rail .rail-btn .grow").allInnerTexts();
  for (const n of names) {
    await page.locator("nav.rail .rail-btn", { hasText: n }).first().click();
    await page.waitForTimeout(400);
    await page.screenshot({ path: `${OUT}/${shotPrefix}-${n.toLowerCase().replace(/[^a-z0-9]+/g, "-")}.png` });
  }
  return names.length ? "" : "no sections found";
}
await check("main-sections", (p) => mainSections(p, "main"), "");

// ---- scenarios (see docs/TESTING.md#regression-matrix for the case IDs)
// `gap` marks an invariant that main doesn't meet yet, with the thread or
// issue that owns the fix: it's reported, not failed. Remove the marker in
// the change that fixes it.
async function scenario(id, query, run, gap) {
  if (!mine(id)) return "";
  const { page, ctx, errors } = await open(query);
  let fail = "";
  try {
    fail = (await run(page)) || "";
  } catch (e) {
    fail = String(e.message ?? e).split("\n")[0];
  }
  const unk = await unknownOf(page).catch(() => []);
  if (unk.length) fail = [fail, `unknown commands: ${unk.join(", ")}`].filter(Boolean).join("; ");
  if (errors.length) fail = [fail, `errors: ${[...new Set(errors)].slice(0, 3).join(" | ")}`].filter(Boolean).join("; ");
  const snap = await page.locator("body").ariaSnapshot().catch(() => "");
  await page.screenshot({ path: `${OUT}/scenario-${id}.png` }).catch(() => {});
  await ctx.close();
  if (gap && fail) record(id, "gap", `known gap (${gap}): ${fail}`);
  else if (gap) record(id, true, `now passes: remove the gap marker (${gap})`);
  else record(id, fail ? false : true, fail);
  return snap;
}
const step = async (page) => {
  await page.evaluate(() => window.__aruStep());
  await page.clock.runFor(1000);
  await page.waitForTimeout(200);
};

// ---- Dot on the closed pill, and the day ticket
await scenario("Y01-dot-visits-and-stops", "w=notch&fresh", async (page) => {
  const led = page.locator(".pill-led");
  for (let i = 0; i < 120 && !/^Dot/.test((await led.getAttribute("aria-label")) ?? ""); i++) await page.clock.runFor(1000);
  if (!/^Dot/.test((await led.getAttribute("aria-label")) ?? "")) return "Dot never came";
  for (let i = 0; i < 30; i++) await page.clock.runFor(100);
  const look = () => page.evaluate(() => document.querySelector(".pill-led").toDataURL());
  await page.screenshot({ path: `${OUT}/dot.png` });
  // Each step waits for the one before to be drawn, which a busy computer
  // does later. It has to hold still before its turn ends, though.
  for (;;) {
    const a = await look();
    for (let i = 0; i < 4; i++) await page.clock.runFor(100);
    const b = await look();
    if (!/^Dot/.test((await led.getAttribute("aria-label")) ?? "")) return "Dot is still moving at the end of its turn";
    if (a === b) return "";
  }
});
// One agent waits on you: Dot paws right after the line that says so. Once it
// has finished instead, Dot comes at once to celebrate, and only once.
await scenario("Y06-dot-and-agents", "w=notch", async (page) => {
  const led = page.locator(".pill-led");
  const says = async () => (await led.getAttribute("aria-label").catch(() => "")) ?? "";
  const until = async (what, s) => {
    for (let i = 0; i < s * 2; i++) {
      if (what.test(await says())) return true;
      await page.clock.runFor(500);
    }
    return false;
  };
  if (!(await until(/^Dot is pawing/, 15))) return `an agent waits, and the pill says "${await says()}"`;
  // Step by step: each waits for the one before to be drawn.
  for (let i = 0; i < 27; i++) await page.clock.runFor(100);
  await page.locator(".shell").screenshot({ path: `${OUT}/dot-paws.png` });
  await page.evaluate(async () => {
    // Dot keeps quiet while a focus timer runs, and the demo has one.
    await window.__TAURI_INTERNALS__.invoke("timer_action", { id: 1, action: "cancel" });
    const all = await window.__TAURI_INTERNALS__.invoke("agents_list");
    const now = Math.floor(Date.now() / 1000);
    window.__aruEmit("agents:changed", all.map((a) => (a.state === "waiting" ? { ...a, state: "done", note: null, ask: null, since: now } : a)));
  });
  if (!(await until(/^Dot is celebrating/, 3))) return `an agent finished, and the pill says "${await says()}"`;
  for (let i = 0; i < 28; i++) await page.clock.runFor(100);
  await page.locator(".shell").screenshot({ path: `${OUT}/dot-cheers.png` });
  await page.clock.runFor(6000);
  return (await until(/^Dot is celebrating/, 15)) ? "Dot celebrates the same agent twice" : "";
});
await scenario("Y02-day-ticket", "w=notch", async (page) => {
  await page.evaluate(() => window.__aruEmit("notch:hover", true));
  await page.locator("button.apps-btn").click();
  await page.locator(".apps-grid .app-tile", { hasText: "Day ticket" }).click();
  const said = await page.locator(".tkt canvas").getAttribute("aria-label");
  if (!/At the screen: 6h 24m/.test(said)) return `the ticket says "${said}"`;
  await page.getByRole("button", { name: "Save picture" }).click();
  await page.getByText("Saved in Pictures").waitFor({ timeout: 3000 });
  await page.screenshot({ path: `${OUT}/ticket.png` });
  // Left open, it keeps up with the day.
  await page.evaluate(() => (window.__aruScreen = 7 * 3600));
  await page.clock.runFor(61_000);
  await page.waitForTimeout(200);
  const later = await page.locator(".tkt canvas").getAttribute("aria-label");
  if (!/At the screen: 7h/.test(later)) return `left open, the ticket still says "${later}"`;
});
await scenario("ticket-next-day", "w=notch", async (page) => {
  await openBoard(page, "Day ticket");
  await page.getByRole("button", { name: "Save picture" }).click();
  await page.getByText("Saved in Pictures").waitFor();
  await page.clock.fastForward(24 * 60 * 60_000);
  await page.waitForTimeout(200);
  return (await page.getByText("Saved in Pictures").count()) ? "yesterday's save is shown on today's ticket" : "";
});

// The song bar: click, drag (letting go below it), and skip. Each lands once.
await scenario("song-bar", "w=notch", async (page) => {
  await openBoard(page, "Now playing");
  await page.evaluate(() => {
    const t = window.__TAURI_INTERNALS__, invoke = t.invoke.bind(t);
    window.__jumps = [];
    t.invoke = (c, a, o) => (c === "media_seek" && window.__jumps.push(Math.round(a.seconds)), invoke(c, a, o));
  });
  const jumps = () => page.evaluate(() => window.__jumps.splice(0));
  const near = (got, want) => got.length === 1 && Math.abs(got[0] - want) <= 4;
  const b = await page.getByLabel("Track position").boundingBox();
  const at = (part) => [b.x + b.width * part, b.y + b.height / 2];
  await page.mouse.click(...at(0.75));
  let got = await jumps();
  if (!near(got, 160)) return `a click at three quarters jumped to ${got}`;
  await page.mouse.move(...at(0.75));
  await page.mouse.down();
  await page.mouse.move(...at(0.5), { steps: 5 });
  await page.mouse.move(b.x + b.width / 4, b.y + 70, { steps: 5 });
  if ((await jumps()).length) return "it jumped before the mouse was let go";
  await page.mouse.up();
  got = await jumps();
  if (!near(got, 53)) return `dragging to a quarter jumped to ${got}`;
  await page.getByLabel("Forward 10 seconds").click();
  got = await jumps();
  return near(got, 64) ? "" : `skipping ahead jumped to ${got}`;
});

await scenario("note-keep-pin", "w=notch", async (page) => {
  await openBoard(page, "Notes");
  const note = page.locator(".note", { hasText: "Launch Friday" });
  await note.locator(".note-body").click();
  await note.getByLabel("Unpin note").click();
  await note.getByLabel("Pin note", { exact: true }).waitFor();
  await page.getByLabel("Edit note").fill("Launch Friday edited");
  await page.locator(".notesp-new .primary").click();
  await page.getByText("Launch Friday edited", { exact: true }).waitFor();
  return (await note.getByLabel("Unpin note").count()) ? "saving the edit pinned the note again" : "";
});

// Opening a note to change it mustn't take the words of the one being written,
// nor of another being changed. Snippets work the same way.
await check("write-drafts-apart", async (page) => {
  await openBoard(page, "Notes");
  const box = page.locator(".notesp-new textarea");
  const [one, two] = [page.locator(".note-body").nth(0), page.locator(".note-body").nth(1)];
  await box.fill("Half a thought");
  await one.click();
  await page.keyboard.type(" and more");
  const changed = await box.inputValue();
  await two.click();
  if (!(await one.innerText()).includes("changes not saved")) return "nothing says the first note has unsaved changes";
  await page.screenshot({ path: `${OUT}/write-drafts-apart-notes.png` });
  await page.keyboard.press("Escape");
  if ((await box.inputValue()) !== "Half a thought") return "cancelling an edit took the new note's words";
  await one.click();
  if ((await box.inputValue()) !== changed) return "opening another note dropped the changes to the first";
  await page.getByRole("button", { name: "Cancel" }).click();
  if ((await box.inputValue()) !== "Half a thought") return "Cancel took the new note's words";
  await one.click();
  if ((await box.inputValue()) === changed) return "Cancel kept the changes it should drop";
  await page.keyboard.type(" done");
  await page.locator(".notesp-new .primary").click();
  await page.locator(".note-text", { hasText: " done" }).waitFor();
  if ((await box.inputValue()) !== "Half a thought") return "saving an edit took the new note's words";

  await openBoard(page, "Snippets");
  const [key, text] = [page.getByLabel("Shortcut", { exact: true }), page.getByLabel("Snippet text")];
  for (const [k, t] of [[";one", "First"], [";two", "Second"]]) {
    await key.fill(k);
    await text.fill(t);
    await page.locator(".notesp-new .primary").click();
    await page.locator(".snip-trigger", { hasText: k }).waitFor();
  }
  await key.fill(";new");
  await text.fill("Half a phrase");
  await page.getByLabel("Edit ;one").click();
  if ((await text.inputValue()) !== "First") return "editing a snippet doesn't show its text";
  await page.getByRole("button", { name: "Cancel" }).click();
  return (await key.inputValue()) === ";new" && (await text.inputValue()) === "Half a phrase" ? "" : "cancelling a snippet took the new one's words";
}, "w=notch", undefined, SYSTEMS.windows);

await scenario("note-type-at-once", "w=notch", async (page) => {
  await openBoard(page, "Notes");
  await page.locator(".note-body", { hasText: "Launch Friday" }).click();
  await page.keyboard.type(" soon");
  return (await page.getByLabel("Edit note").inputValue()).endsWith(" soon") ? "" : "typing after clicking a note goes nowhere";
});

await scenario("command-return", "w=notch", async (page) => {
  await page.evaluate(() => window.__aruEmit("notch:command", true));
  const box = page.getByLabel("Command bar", { exact: true });
  for (const panel of ["Timers", "Notes"]) {
    await box.fill(panel);
    await page.locator(".cmd-row").filter({ hasText: panel }).first().click();
    await page.locator(".board-title h1").waitFor();
    if (panel === "Timers") {
      await page.locator("button.apps-btn").click();
      await page.getByLabel("Back to search").click();
    }
  }
  return (await page.locator(".board-title h1").innerText()) === "Notes" ? "" : "search opened the panel list instead of Notes";
});

await scenario("Y02-day-ticket-empty", "w=notch&fresh", async (page) => {
  await page.evaluate(() => window.__aruEmit("notch:hover", true));
  await page.locator("button.apps-btn").click();
  await page.locator(".apps-grid .app-tile", { hasText: "Day ticket" }).click();
  await page.getByText("Nothing to print yet").waitFor({ timeout: 3000 });
});

await scenario("update-status", "w=notch&fixture=update-status", async (page) => {
  await openBoard(page);
  const version = page.locator("button.ver");
  await version.filter({ hasText: "Retry status" }).waitFor({ timeout: 2500 });
  await step(page);
  await version.click();
  await version.filter({ hasText: /^v\d+\.\d+\.\d+$/ }).waitFor({ timeout: 2500 });
  return "";
});

// A volume or brightness change shows on the closed pill for a moment, without
// growing it or losing the ticker's place, then the readings come back.
await scenario("levels", "w=notch", async (page) => {
  const face = page.locator(".pill-face.level-face");
  const send = (l) => page.evaluate((x) => window.__aruEmit("notch:level", x), l);
  await send({ kind: "volume", value: 62, muted: false });
  await face.waitFor({ timeout: 2500 });
  if ((await page.getByRole("meter", { name: "Volume" }).getAttribute("aria-valuenow")) !== "62") return "wrong volume";
  if ((await page.locator(".shell").getAttribute("class")).includes("peek")) return "the pill grew";
  await page.screenshot({ path: `${OUT}/level-volume.png` });
  await page.clock.runFor(1000);
  await send({ kind: "brightness", value: 40, muted: false });
  await page.getByRole("meter", { name: "Screen brightness" }).waitFor({ timeout: 2500 });
  await page.clock.runFor(1000);
  if (!(await face.count())) return "a new change didn't keep it up";
  await page.clock.runFor(1000);
  await face.waitFor({ state: "detached", timeout: 2500 });
  await page.locator(".pill-led").waitFor({ timeout: 2500 });
  return "";
});

// The mock consumes the package on install failure, just like the native updater.
await scenario("update-retry", "w=notch&fixture=update-retry", async (page) => {
  await openBoard(page);
  const version = page.locator("button.ver");
  const wait = (label) => version.filter({ hasText: label }).waitFor({ timeout: 2500 });
  await version.click();
  await wait("Retry check");
  // Aru's own tooltip holds the title while the pointer is on it.
  await page.mouse.move(5, 700);
  if (!(await version.getAttribute("title")).includes("GitHub")) return "check failure has no explanation";
  await version.click();
  await wait("Update to v99.0.0");
  await version.click();
  await wait("Install failed");
  await version.click();
  await wait("Update to v99.0.0");
  return "";
});

await scenario("update-notes", "w=notch", async (page) => {
  await openBoard(page);
  const version = page.locator("button.ver");
  const notes = page.locator("button.ver-notes");
  const opacity = () => notes.evaluate((el) => getComputedStyle(el).opacity);
  if ((await opacity()) !== "0") return "What's new shows before the version is pointed at";
  await version.hover();
  await page.waitForTimeout(300);
  if ((await opacity()) !== "1") return "What's new doesn't appear beside the version";
  await page.screenshot({ path: `${OUT}/update-notes.png` });
  await notes.click({ timeout: 2500 });
  // Reading the notes never gets in the way of checking for updates.
  await version.filter({ hasText: /^v\d+\.\d+\.\d+$/ }).click({ timeout: 2500 });
  await version.filter({ hasText: "Up to date" }).waitFor({ timeout: 2500 });
  return "";
});

// The same fact shows in several places: they must all say the same, also
// after it changes. Each part can be right by itself and Aru still wrong.
await scenario("S01-places-agree", "w=notch", async (page) => {
  const main = await open("");
  const wrong = [];
  const same = (what, places) => {
    if (new Set(Object.values(places)).size !== 1) wrong.push(`${what}: ${Object.entries(places).map(([k, v]) => `${k} says ${v}`).join(", ")}`);
  };
  const say = (where, sel) => where.locator(sel).first().innerText({ timeout: 2500 }).then((t) => t.replace(/\s+/g, " ").trim());
  const label = (where, sel) => where.locator(sel).first().getAttribute("aria-label", { timeout: 2500 });
  const number = (t) => Number(String(t).replace(/,/g, "").match(/\d+(\.\d+)?/)?.[0] ?? NaN);
  const go = async (panel) => {
    await page.locator("button.apps-btn").click();
    await page.locator(".apps-grid .app-tile", { hasText: panel }).first().click();
    await page.waitForTimeout(350);
  };
  const section = async (name) => {
    await main.page.locator("nav.rail .rail-btn", { hasText: name }).first().click();
    await main.page.waitForTimeout(400);
  };
  const board = page.locator(".board");
  const sum = (texts) => texts.reduce((n, t) => n + number(t.match(/(\d+)\s*$/)?.[1] ?? 0), 0);

  await openBoard(page, "Home");
  const unread = async (when) => {
    await go("Home");
    const home = number(await board.getByRole("button", { name: /^Mail: / }).getAttribute("aria-label"));
    await go("Mail");
    const panel = number(await board.getByRole("img", { name: /unread/ }).first().getAttribute("aria-label"));
    const each = sum(await board.getByRole("button", { name: /@example\.com \d+$/ }).allInnerTexts());
    await section("Inbox");
    same(`unread mail${when}`, {
      Home: home,
      "Mail panel": panel,
      "its accounts together": each,
      "main window's menu": number((await label(main.page, "nav.rail .rail-btn")).replace(/^\D*/, "")),
      "All inboxes": number(await main.page.getByRole("button", { name: /^All inboxes/ }).innerText()),
    });
  };
  await unread("");
  const more = [{ account: "alex@example.com", primary: 7, inbox: 46, error: null }, { account: "alex.studio@example.com", primary: 2, inbox: 13, error: null }];
  for (const w of [page, main.page]) await w.evaluate((u) => window.__aruEmit("mail:unread", u), more);
  await unread(" after new mail");

  await go("Home");
  const next = await board.locator("button", { has: page.getByRole("heading", { name: "Up next" }) }).locator("p").first().innerText();
  const waiting = await board.locator("button", { has: page.getByRole("heading", { name: "Needs you" }) }).getByRole("img").getAttribute("aria-label");
  await go("Calendar");
  const first = await board.locator("li").first().innerText();
  if (!first.includes(next)) wrong.push(`next event: Home says ${next}, Calendar starts with ${first.replace(/\s+/g, " ")}`);
  await section("Calendar");
  if (!(await main.page.getByRole("button", { name: new RegExp(`^${next}`) }).count())) wrong.push(`next event: ${next} isn't in the main window's calendar`);

  // Every agent Aru knows of has a row of its own that can be told apart.
  await go("Agents");
  const known = await page.evaluate(() => window.__aruAgents.length);
  const rows = await board.locator(".agents-row:not(.head)").evaluateAll((all) => all.map((r) => r.textContent.replace(/\d+[smh]\b/g, "").trim()));
  same("agents", { "Aru knows": known, "the panel lists": rows.length, "different ones": new Set(rows).size });
  if (!rows.some((r) => r.toUpperCase().includes(waiting.toUpperCase()))) wrong.push(`Home says ${waiting} needs you; it isn't in the Agents panel`);

  await go("System");
  await board.getByRole("button", { name: "Performance" }).click();
  await page.waitForTimeout(300);
  same("battery", { "top of the board": number(await say(page, ".batt")), "System panel": number(await board.getByRole("meter", { name: "Battery charge" }).getAttribute("aria-valuenow")) });

  const limits = (where) => where.getByRole("meter").evaluateAll((all) => all.map((m) => m.getAttribute("aria-valuenow")).join(" "));
  await go("AI usage");
  await section("AI usage");
  same("AI limits", { "notch panel": await limits(board), "main window": await limits(main.page.locator("main")) });

  // ₹86.5K on the notch is ₹86,500 in the window.
  const full = (t) => Math.round(number(t) * (/K/.test(t) ? 1000 : 1) / 100);
  await go("Money");
  await section("Money");
  const led = async (where, i) => full(await where.getByRole("img", { name: /^₹/ }).nth(i).getAttribute("aria-label"));
  for (const [i, what] of ["money in", "money out"].entries()) same(`${what} this month (hundreds)`, { "notch panel": await led(board, i), "main window": await led(main.page.locator("main"), i) });

  if (main.errors.length) wrong.push(`main window: ${main.errors[0]}`);
  await main.ctx.close();
  return wrong.join("; ");
});

// Save, switch away immediately and read back the actual stored values.
await scenario("write-switch", "w=notch", async (page) => {
  await openBoard(page, "Scratchpad");
  const pad = page.locator(".scratch textarea");
  await pad.fill("😀".repeat(5001));
  await page.locator(".scratch [role=alert]").waitFor({ timeout: 2000 });
  await pad.fill("First draft");
  await page.locator("button.apps-btn").click();
  await page.locator(".apps-grid .app-tile", { hasText: "LED message" }).click();
  await page.locator(".msgp input[aria-label=Message]").fill("Back at 5");
  await page.locator("button.apps-btn").click();
  await page.locator(".apps-grid .app-tile", { hasText: "Scratchpad" }).click();
  if (await pad.inputValue() !== "First draft") return "scratchpad lost the last edit";
  const saved = await page.evaluate(() => window.__TAURI_INTERNALS__.invoke("settings_all"));
  if (saved.scratchpad !== "First draft" || saved["message.text"] !== "Back at 5") return "panel switch lost a save";
  return "";
});

await scenario("write-note-retry", "w=notch&fixture=note-retry", async (page) => {
  await openBoard(page, "Notes");
  const input = page.locator(".notesp-new textarea");
  const add = page.locator(".notesp-new .primary");
  await input.fill("Keep this draft");
  await add.click();
  await page.locator(".notesp-new [role=alert]").waitFor({ timeout: 2000 });
  if (await input.inputValue() !== "Keep this draft") return "failed save cleared the note";
  await add.click();
  await page.locator(".note-text", { hasText: "Keep this draft" }).waitFor({ timeout: 2000 });
  if (await input.inputValue() || await page.locator(".notesp-new [role=alert]").count()) return "retry left stale editor state";
  return "";
});

// The board closes when the mouse leaves it, half way through a note too.
await check("write-draft-kept", async (page) => {
  const boxes = { Notes: [".notesp-new textarea", "Half a note"], Snippets: ['.notesp-new [aria-label="Snippet text"]', "Half a phrase"] };
  for (const [panel, [box, words]] of Object.entries(boxes)) {
    await openBoard(page, panel);
    await page.locator(box).fill(words);
    await page.evaluate(() => window.__aruEmit("notch:hover", false));
    await page.locator(box).waitFor({ state: "detached", timeout: 5000 });
    await openBoard(page, panel);
    const now = await page.locator(box).inputValue();
    if (now !== words) return `${panel}: closing the notch left "${now}" of what was typed`;
  }
  return "";
}, "w=notch", undefined, SYSTEMS.windows);

// A Mac doesn't let Aru hear the keyboard until it's allowed: say so, then stop saying so.
await check("write-snippets-mac", async (page) => {
  await openBoard(page, "Snippets");
  const note = page.locator(".notesp-new .notice", { hasText: "Accessibility" });
  await note.waitFor({ timeout: 5000 });
  await page.screenshot({ path: `${OUT}/write-snippets-mac.png` });
  await note.getByRole("button", { name: "Allow" }).click();
  await note.waitFor({ state: "detached", timeout: 2000 });
  return "";
}, "w=notch&access=no", undefined, SYSTEMS.mac);

// Obsidian open on the same note: neither side's words may vanish.
await scenario("vault-elsewhere", "fixture=vault-elsewhere", async (page) => {
  page.setDefaultTimeout(5000);
  await page.locator("nav.rail .rail-btn", { hasText: "Vault" }).first().click();
  await page.locator(".tree-row", { hasText: "Projects" }).click();
  await page.locator(".tree-row", { hasText: "Launch plan" }).click();
  await page.locator(".editor .seg button", { hasText: "Edit" }).click();
  const box = page.locator(".editor textarea");
  const disk = () => page.evaluate(() => window.__aruDisk);
  const elsewhere = (t) => page.evaluate((t) => void (window.__aruDisk = t), t);
  // Nothing typed here: coming back to Aru shows the other app's version.
  await elsewhere("from Obsidian");
  await page.evaluate(() => window.dispatchEvent(new Event("focus")));
  await page.waitForTimeout(300);
  if (await box.inputValue() !== "from Obsidian") return "still shows the old text after another app changed it";
  // Typed in both places: ask, and write over nothing meanwhile.
  await elsewhere("more from Obsidian");
  await box.fill("typed in Aru");
  await page.waitForTimeout(1200);
  if (await disk() !== "more from Obsidian") return `Aru wrote over the other app's words with "${await disk()}"`;
  await page.screenshot({ path: `${OUT}/vault-elsewhere.png` });
  await page.locator(".editor .link-btn", { hasText: "Keep what's here" }).click();
  await page.waitForTimeout(300);
  if (await disk() !== "typed in Aru") return "Keep what's here didn't save it";
  await elsewhere("third version");
  await box.fill("typed again");
  await page.waitForTimeout(1200);
  await page.locator(".editor .link-btn", { hasText: "use the other version" }).click();
  await page.waitForTimeout(1200);
  if (await box.inputValue() !== "third version" || await disk() !== "third version") return "use the other version kept something else";
  return await page.locator(".editor .link-btn").count() ? "still asks which one to keep" : "";
});

// Answers `command` `ms` later than the mock does, like a slow network.
const slow = (page, command, ms) =>
  page.evaluate(
    ([command, ms]) => {
      const tauri = window.__TAURI_INTERNALS__;
      const invoke = tauri.invoke.bind(tauri);
      window.__aruCalls = [];
      tauri.invoke = async (cmd, args, options) => {
        if (cmd === command) {
          window.__aruCalls.push(args);
          await new Promise((r) => setTimeout(r, ms));
        }
        return invoke(cmd, args, options);
      };
    },
    [command, ms],
  );

// The Mail panel shows what the background check already loaded, however
// slow the mail server is, and asks for no more than it can show.
await scenario("M02-mail-opens-at-once", "w=notch", async (page) => {
  await slow(page, "mail_list", 60_000);
  await openBoard(page, "Mail");
  if ((await page.locator(".mailp-row").count()) !== 6) return "the list isn't there as soon as Mail opens";
  // A check that finds one more loads it behind the list you're reading.
  await page.evaluate(() => window.__aruEmit("mail:unread", [{ account: "alex@example.com", primary: 4, inbox: 42, error: null }, { account: "alex.studio@example.com", primary: 1, inbox: 12, error: null }]));
  await page.waitForTimeout(200);
  if ((await page.locator(".mailp-row").count()) !== 6) return "the list went away while a newer one was loading";
  const limits = await page.evaluate(() => window.__aruCalls.map((c) => c.limit));
  if (!limits.length) return "a new unread count didn't load the newer mail";
  return limits.every((n) => n === 6) ? "" : `asked for ${limits} messages per account`;
});

// Pause answers the click, not the player's report of it.
await scenario("media-pause-at-once", "w=notch", async (page) => {
  await openBoard(page, "Now playing");
  await slow(page, "media_control", 60_000);
  await page.locator(".np-play[aria-label=Pause]").click();
  await page.waitForTimeout(100);
  return (await page.locator(".np-play[aria-label=Play]").count()) ? "" : "Pause still shown after clicking it";
});

await scenario("write-undo", "w=notch", async (page) => {
  await openBoard(page, "Notes");
  const note = page.locator(".note", { hasText: "Book recs from Priya" });
  await note.hover();
  await note.getByRole("button", { name: "Delete note" }).click();
  await note.waitFor({ state: "detached", timeout: 2000 });
  await page.getByRole("button", { name: "Undo", exact: true }).click();
  await note.waitFor({ timeout: 2000 });
  await page.locator("button.apps-btn").click();
  await page.locator(".apps-grid .app-tile", { hasText: "Scratchpad" }).click();
  const pad = page.locator(".scratch textarea");
  const before = await pad.inputValue();
  await page.getByRole("button", { name: "Clear", exact: true }).click();
  if (await pad.inputValue()) return "Clear left text behind";
  await page.getByRole("button", { name: "Undo", exact: true }).click();
  return (await pad.inputValue()) === before ? "" : "Undo didn't bring the scratchpad back";
});

// Reading the Clipboard panel must not cost more the more you copied: words are
// counted for the copy you point at, not for all of them each time, and the
// copies aren't gone through again with every machine reading.
await scenario("clipboard-counts-one", "w=notch", async (page) => {
  await page.evaluate(() => {
    window.__n = { counted: 0, looked: 0 };
    const S = Intl.Segmenter;
    Intl.Segmenter = class extends S {
      constructor(...a) {
        super(...a);
        window.__n.counted++;
      }
    };
    const trim = String.prototype.trim;
    String.prototype.trim = function () {
      if (String(this).startsWith("Does Tuesday")) window.__n.looked++;
      return trim.call(this);
    };
  });
  await openBoard(page, "Clipboard");
  await page.getByLabel("Search clipboard").fill("e");
  if (await page.evaluate(() => window.__n.counted)) return `opening and searching counted the words of ${await page.evaluate(() => window.__n.counted)} copies`;
  // The Text filter looks at every copy each time the panel is drawn.
  await page.getByRole("button", { name: "Text", exact: true }).click();
  await page.evaluate(() => (window.__n.looked = 0));
  await page.clock.runFor(20_000);
  const looked = await page.evaluate(() => window.__n.looked);
  if (looked > 5) return `redrawn with the machine readings: ${looked} looks at one copy in 20 s`;
  const row = page.locator(".clip").first();
  await row.locator(".clip-meta").hover();
  await page.clock.runFor(1000);
  const tip = await page.locator(".tip").innerText();
  if (!/^\d+ words? · \d+ chars?$/.test(tip)) return `the tooltip says "${tip}"`;
  await page.mouse.move(5, 700);
  if ((await row.locator(".clip-meta").getAttribute("title")) !== tip) return "the title was lost";
  await page.locator(".clip-body").nth(1).focus();
  if (!(await page.locator(".clip-meta").nth(1).getAttribute("title"))) return "no word count for a copy reached with the keyboard";
  return "";
});

await scenario("system-delete-in-search", "w=notch", async (page) => {
  await openBoard(page, "System");
  await page.locator("button.tm-row", { hasText: "Browser" }).first().click();
  const search = page.getByLabel("Search processes");
  await search.fill("Brows");
  await search.press("Home");
  await search.press("Delete");
  if (await search.inputValue() !== "rows") return "Delete didn't edit the search text";
  if (await page.evaluate(() => window.__aruEnded)) return "editing search ended a process";
  return "";
});

// Restarting: one click on the row; unsaved work gets a proper question first.
await scenario("system-restart", "w=notch", async (page) => {
  await openBoard(page, "System");
  const again = async (name) => {
    await page.locator("li.tm-li", { hasText: name }).first().hover();
    await page.getByRole("button", { name: `Restart ${name}` }).click();
  };
  const said = page.locator(".tm-msg");
  if (await page.getByRole("button", { name: /Restart (Aru|System)/ }).count()) return "offers to restart Aru or the system";
  await page.locator("li.tm-li", { hasText: "Browser" }).first().hover();
  await page.screenshot({ path: `${OUT}/restart-row.png` });
  await again("Browser");
  await page.clock.runFor(2000);
  if (!/Restarted Browser and cleared 340 MB/.test(await said.innerText())) return `one click didn't restart it: ${await said.innerText()}`;
  await again("Code editor");
  await page.clock.runFor(1000);
  const ask = page.getByRole("alertdialog", { name: "Restart without saving?" });
  if (!/unsaved work/.test(await ask.innerText())) return "no question about unsaved work";
  await page.waitForTimeout(500);
  await page.screenshot({ path: `${OUT}/restart-ask.png` });
  // The pointer goes to the app's own question; this one stays.
  await page.evaluate(() => window.__aruEmit("notch:hover", false));
  await page.clock.runFor(2000);
  if (!(await ask.isVisible())) return "the question went away with the pointer";
  await ask.getByRole("button", { name: "Save first" }).click();
  await page.waitForTimeout(100);
  if ((await ask.count()) || (await page.locator(".shell.open").count())) return "still in the way of saving";
  await page.evaluate(() => window.__aruEmit("notch:hover", true));
  await page.waitForTimeout(300);
  if (!/once you've saved/.test(await said.innerText())) return "doesn't say it's waiting";
  await said.getByRole("button", { name: "Don't restart" }).click();
  await again("Search indexer");
  await page.getByRole("alertdialog", { name: "Restart Search indexer?" }).waitFor();
  await page.keyboard.press("Escape");
  await page.waitForTimeout(100);
  if ((await page.getByRole("alertdialog").count()) || (await page.evaluate(() => window.__aruAnswered)) !== "stop") return "Escape isn't a no";
  await again("Code editor");
  await page.clock.runFor(1000);
  await ask.getByRole("button", { name: "Yes, restart anyway" }).click();
  await page.clock.runFor(2000);
  if (!/Restarted Code editor/.test(await said.innerText())) return "yes didn't restart it";
  return "";
});

await scenario("tools-ranking", "w=notch", async (page) => {
  await openBoard(page, "Tools");
  const input = page.getByLabel("Find a tool");
  await input.fill("zones compare");
  await input.press("ArrowDown");
  if (!await page.locator('[data-tool="world-clock"]:focus').count()) return "wrong first result";
  await page.keyboard.press("Enter");
  await page.getByRole("button", { name: "All tools", exact: true }).click();
  if (!await page.locator('[data-tool="world-clock"]:focus').count()) return "lost focus after returning to tools";
  await input.press("Escape");
  if (await input.inputValue()) return "Escape did not clear tool search";
  return "";
});

await check("tools-chrome-tabs", async (page) => {
  await openBoard(page, "Tools");
  await page.locator('[data-tool="chrome-tabs"]').click();
  const sw = (name) => page.getByRole("switch", { name, exact: true });
  const on = async (name) => (await sw(name).getAttribute("aria-checked")) === "true";
  if (await on("All Gmails")) return "All Gmails is on while one is off";
  await sw("All Gmails").click();
  if (!(await on("All Gmails")) || !(await on("Side tabs for alex.photos.demo@gmail.com"))) return "All Gmails didn't turn every Gmail on";
  if (await on("Side tabs for alex.studio@example.com")) return "All Gmails changed another account";
  if ((await page.getByText("Moves when you next open it").count()) !== 1) return "the closed profile doesn't say it waits";
  await sw("All other accounts").click();
  await sw("Side tabs for Side projects").click();
  if (await on("All other accounts")) return "the group stays on with one of it off";
  await page.screenshot({ path: `${OUT}/chrome-tabs.png` });
  return "";
}, "w=notch", undefined, SYSTEMS.windows);

// W10: a task goes to the cloud from the command bar, a question is only
// answered by the user, and more messages can follow.
await scenario("W10-cloud-tasks", "w=notch", async (page) => {
  const title = () => page.locator(".board-title h1").innerText();
  await openBoard(page, "Tools");
  await page.locator('[data-tool="cloud-tasks"]').click();
  if ((await title()) !== "Cloud tasks") return "the tile in Tools doesn't open the panel";
  await page.locator(".dock-btn").first().click();
  if (await page.locator('.dock-btn[aria-label="Cloud tasks"]').count()) return "it's in the bottom row, not behind More";
  await page.locator(".dock-more").hover();
  await page.clock.runFor(200);
  await page.screenshot({ path: `${OUT}/cloud-tasks-more.png` });
  await page.locator(".more-btn", { hasText: "Cloud tasks" }).click();
  if ((await title()) !== "Cloud tasks") return "the icon behind More doesn't open the panel";
  const task = page.getByLabel("Task", { exact: true });
  const send = page.getByRole("button", { name: "Send", exact: true });
  if (await send.isEnabled()) return "an empty task can be sent";
  await task.fill("Fix the login bug\nIt only fails on Safari");
  await page.getByRole("group", { name: "Model" }).getByText("Haiku", { exact: true }).click();
  await page.screenshot({ path: `${OUT}/cloud-tasks-write.png` });
  await page.getByText("Goes to alex@example.com").waitFor();
  await send.click();
  await page.getByText("shop · Haiku").waitFor();
  if (await task.inputValue()) return "the sent task is still in the box";
  await page.getByLabel("Message to Fix the login bug").fill("Add a test too");
  await page.keyboard.press("Enter");
  await page.getByText("Message sent").waitFor();
  if (!(await page.getByText("Message sent").evaluate((el) => {
    const r = el.getBoundingClientRect();
    return el.contains(document.elementFromPoint(r.x + 4, r.y + r.height / 2));
  }))) return "Message sent is out of sight";
  await page.screenshot({ path: `${OUT}/cloud-tasks-sent.png` });
  await task.fill("Add opening hours");
  await page.getByLabel("Project", { exact: true }).selectOption({ label: "garden-site" });
  await send.click();
  await page.getByText("Claude Code asks first").waitFor();
  await page.screenshot({ path: `${OUT}/cloud-tasks-ask.png` });
  await page.getByRole("button", { name: "No, don't start the session" }).click();
  await page.getByText("Nothing was uploaded").waitFor();
  if ((await task.inputValue()) !== "Add opening hours") return "saying no lost the task";
  if (await page.getByLabel("Message to Add opening hours").count()) return "a task that never started is listed";
  return "";
});

// W10: the same panel hands a task to T3 Code on this computer.
await scenario("W10-t3-code", "w=notch&t3", async (page) => {
  await openBoard(page, "Cloud tasks");
  await page.getByRole("group", { name: "Where it runs" }).getByText("T3 Code", { exact: true }).click();
  await page.getByLabel("Task", { exact: true }).fill("Add a test for refunds");
  await page.getByLabel("Agent and model").selectOption({ label: "Codex · GPT-6-Astra" });
  await page.screenshot({ path: `${OUT}/t3-write.png` });
  await page.getByRole("button", { name: "Start", exact: true }).click();
  await page.getByText("shop · T3 Code · Codex · GPT-6-Astra").waitFor();
  await page.getByRole("button", { name: "How Add a test for refunds stands" }).click();
  await page.getByText("All 42 pass").waitFor();
  await page.screenshot({ path: `${OUT}/t3-answer.png` });
  await openBoard(page, "AI usage");
  await page.getByText("Grok Build · T3 Code").waitFor();
  await page.screenshot({ path: `${OUT}/t3-usage.png` });
  return "";
});

await scenario("W10-t3-code-closed", "w=notch&t3=off", async (page) => {
  await openBoard(page, "Cloud tasks");
  await page.getByRole("group", { name: "Where it runs" }).getByText("T3 Code", { exact: true }).click();
  await page.getByText("T3 Code isn't running").waitFor();
  await page.getByLabel("Task", { exact: true }).fill("Add a test");
  return (await page.getByRole("button", { name: "Start", exact: true }).isEnabled()) ? "a task can be sent to a closed T3 Code" : "";
});

await scenario("sound-fade-return", "w=notch", async (page) => {
  await openBoard(page, "Sounds");
  const fade = page.getByRole("group", { name: "Fade out after" }).getByText("30 min", { exact: true });
  await fade.click();
  await page.locator("button.apps-btn").click();
  await page.locator(".apps-grid .app-tile", { hasText: "Sounds" }).click();
  if (await fade.getAttribute("aria-pressed") !== "true") return "active fade time was lost";
  return "";
});

// M01: every account fails to sync. Home must not say all read.
await scenario("M01-mail-offline", "w=notch&fixture=mail-offline", async (page) => {
  await openBoard(page);
  const before = await page.locator("[aria-label='All read'], [aria-label$=' unread']").count();
  if (!before) return "mail tile not found before the failure";
  await step(page);
  if (await page.locator("[aria-label='All read']").count()) return "Home says All read while every account failed to sync";
  return "";
});

// Auto must never start from a single click or include a Codex session.
await scenario("Judge-opt-in", "w=notch", async (page) => {
  await openBoard(page, "Agents");
  const panel = page.locator(".judge");
  const button = (name) => panel.getByRole("button", { name, exact: true });
  await button("Manual").waitFor();
  if (await button("Manual").getAttribute("aria-pressed") !== "true") return "Judge didn't start in Manual";
  await button("Assisted").click();
  await panel.locator('button[aria-pressed="true"]', { hasText: "Assisted" }).waitFor();
  await button("Auto").click();
  if (!(await button("Enable Auto").isDisabled())) return "Auto has a default selection";
  const sessions = panel.getByLabel("Claude Code session");
  if ((await sessions.innerText()).includes("C:/code/api")) return "Codex is selectable";
  await sessions.selectOption({ index: 1 });
  await button("Enable Auto").click();
  // Suggestions were on before, so stopping Auto goes back to them.
  await button("Stop Auto").click();
  await panel.locator('button[aria-pressed="true"]', { hasText: "Assisted" }).waitFor();
  await button("Manual").click();
  await panel.locator('button[aria-pressed="true"]', { hasText: "Manual" }).waitFor();
  return "";
});

// A01: sessions read from other agent apps (here Antigravity) show on the
// board under their own app's name, and Judge never offers them.
await scenario("A01-agent-apps", "w=notch", async (page) => {
  await openBoard(page, "Agents");
  const row = page.locator(".agents-row", { hasText: "shop" });
  await row.waitFor();
  const text = await row.innerText();
  if (!/Antigravity/.test(text)) return `the Antigravity session isn't labelled: ${text}`;
  if (!/Add a dark mode toggle/.test(text)) return "the Antigravity prompt is missing";
  if ((await page.locator(".judge").getByLabel("Claude Code session").innerText().catch(() => "")).includes("c:/code/shop")) return "Judge offers an Antigravity session";
  return "";
});

// P01: agent A asks, a song starts, agent B asks, A's wait runs out. The
// pill never loses the way to a waiting request, and only B can be allowed.
async function collision(page) {
  // The peek's title is drawn on an LED canvas: read it the way a screen reader does.
  const status = () => page.locator(".peek-face").ariaSnapshot().catch(() => "");
  await step(page); // A asks (board closed: the notch peeks)
  if (!/website/i.test(await status())) return "A's request isn't shown";
  await page.clock.runFor(500);
  await step(page); // a new song half a second later
  if (!/website/i.test(await status())) return "the song replaced A's request";
  await step(page); // B asks
  await step(page); // A's wait runs out
  await page.clock.runFor(25_000); // past every peek timeout
  if ((await page.locator(".pill-lamp.asking").count()) !== 1) return "the pill shows no sign that agents are waiting";
  await openBoard(page); // hovering goes straight to the requests
  const a = page.getByRole("region", { name: /website asks/ });
  const b = page.getByRole("region", { name: /aru asks/ });
  if (!(await b.count())) return "B's request isn't reachable";
  if (!(await b.getByRole("button", { name: "Allow once" }).count())) return "B can't be answered";
  if (await a.getByRole("button", { name: "Allow once" }).count()) return "Allow is still offered on A after its wait ran out";
  return "";
}
const c1 = await scenario("P01-collision", "w=notch&fixture=collision", collision);
const c2 = await scenario("P01-collision-repeat", "w=notch&fixture=collision", collision);
// How many seconds went by depends on the machine, everything else must match.
const [t1, t2] = [c1, c2].map((t) => t.replace(/\b\d+s\b/g, "Ns"));
if (c1 || c2) record("P01-deterministic", t1 === t2, t1 === t2 ? "" : "two runs rendered different accessibility trees");

// P02: Allow clicked, but Claude never took the answer. The notch says so
// instead of claiming it was sent. A Claude desktop app request offers Allow
// too (the hook runs alongside the app's own prompt; first answer applies).
await scenario("P02-allow-undelivered", "w=notch&fixture=undelivered", async (page) => {
  await openBoard(page, "Agents");
  const a = page.getByRole("region", { name: /website asks/ });
  const b = page.getByRole("region", { name: /aru asks/ });
  if (!(await b.getByRole("button", { name: "Allow once" }).count())) return "no Allow for a Claude desktop app request";
  if (await b.getByText(/Answer it in the Claude app/).count()) return "Claude desktop app request still says Aru can't answer it";
  await a.getByRole("button", { name: "Allow once" }).click();
  await page.waitForTimeout(300);
  if (await a.getByRole("button", { name: "Allow once" }).count()) return "Allow still offered after the answer didn't arrive";
  if (!(await a.getByText(/didn't get this answer/).count())) return "notch doesn't say the answer didn't arrive";
  return "";
});

// P03: Claude's questions and plan, and a Codex request, answered from the
// notch. What is sent must be exactly what was picked and typed.
await scenario("P03-questions-and-plans", "w=notch&fixture=questions", async (page) => {
  await openBoard(page, "Agents");
  const sent = () => page.evaluate(() => JSON.stringify(window.__aruAnswered ?? null));
  const ask = page.getByRole("region", { name: /website has a question/ });
  const send = ask.getByRole("button", { name: "Send answers" });
  await ask.getByRole("button", { name: /SQLite/ }).click();
  if (!(await send.isDisabled())) return "answers can be sent with a question still open";
  await ask.getByRole("button", { name: /Postgres/ }).click();
  await ask.getByRole("button", { name: /Email link/ }).click();
  await ask.getByLabel("Your own answer to: What should sign-in support?").fill("SMS codes");
  await send.click();
  await ask.waitFor({ state: "detached" });
  if ((await sent()) !== '{"id":11,"answers":{"Where should sessions be stored?":["Postgres"],"What should sign-in support?":["Email link","SMS codes"]}}') return `wrong answers sent: ${await sent()}`;
  const plan = page.getByRole("region", { name: /aru has a plan ready/ });
  await plan.getByLabel("What to change in the plan").fill("Start with refunds");
  if (!(await plan.getByRole("button", { name: "Start, ask before edits" }).isDisabled())) return "starting the plan would drop the typed note";
  await plan.getByRole("button", { name: "Send changes" }).click();
  await plan.waitFor({ state: "detached" });
  if ((await sent()) !== '{"id":12,"choice":"keep","note":"Start with refunds"}') return `wrong plan answer sent: ${await sent()}`;
  const codex = page.getByRole("region", { name: /api asks for permission/ });
  await codex.getByRole("button", { name: "Allow once" }).click();
  await codex.waitFor({ state: "detached" });
  await page.getByRole("button", { name: "Show terminal for website" }).click();
  if ((await page.evaluate(() => window.__aruShown)) !== "a1") return "Show didn't ask for the right session";
  return "";
});

// P04: "Always allow" says what it covers first, can be backed out of, and is
// only there when Claude Code suggested a rule.
await scenario("P04-always-allow", "w=notch", async (page) => {
  await openBoard(page, "Agents");
  const ask = page.getByRole("region", { name: /website asks for permission/ });
  await ask.getByRole("button", { name: "Always allow…" }).click();
  const step = ask.getByRole("group", { name: "Always allow" });
  if (!/starts with npm run\b[\s\S]*starts with npx lighthouse[\s\S]*In this project/.test(await step.innerText())) return `doesn't say what it covers: ${await step.innerText()}`;
  if (await page.evaluate(() => window.__aruAnswered)) return "sent before it was confirmed";
  await step.getByRole("button", { name: "Back" }).click();
  if (!(await ask.getByRole("button", { name: "Allow once" }).count())) return "Back doesn't bring Allow once back";
  await ask.getByRole("button", { name: "Always allow…" }).click();
  await step.getByRole("button", { name: "Always allow" }).click();
  await ask.waitFor({ state: "detached" });
  const sent = await page.evaluate(() => JSON.stringify(window.__aruAnswered));
  if (sent !== '{"id":1,"always":true}') return `wrong answer sent: ${sent}`;
  return "";
});
// Two projects with one name: each card and row says which folder it is.
await scenario("P04-same-name", "w=notch", async (page) => {
  await page.evaluate(() => {
    const a = window.__aruAgents.find((x) => x.id === "a1");
    Object.assign(a, { project: "api", cwd: "C:/work/client-a/api" });
    Object.assign(window.__aruAgents.find((x) => x.id === "a2"), { project: "api", cwd: "C:/work/client-b/api", state: "waiting", ask: { ...a.ask, id: 2, always: null } });
    window.__aruEmit("agents:changed", window.__aruAgents.map((x) => ({ ...x })));
  });
  await openBoard(page, "Agents");
  for (const one of ["client-a/api", "client-b/api"]) {
    const card = page.getByRole("region", { name: `${one} asks for permission` });
    if (!(await card.getByText(`In C:/work/${one}`).count())) return `the card doesn't say it is ${one}`;
    if (!(await page.getByRole("list", { name: "Coding agents" }).getByText(one).count())) return `the list doesn't say it is ${one}`;
  }
  await page.screenshot({ path: `${OUT}/P04-same-name-cards.png` });
  return "";
});
await scenario("P04-no-always-allow", "w=notch&fixture=undelivered", async (page) => {
  await openBoard(page, "Agents");
  const ask = page.getByRole("region", { name: /aru asks for permission/ });
  if (await ask.getByRole("button", { name: /Always allow/ }).count()) return "offered without a rule from Claude Code";
  return "";
});

// P05: Copilot's, Kilo's and Antigravity's requests are answered from the notch, OpenCode's question is
// only shown, and each is offered its own connection until it has one.
await scenario("P05-copilot-and-opencode", "w=notch&fixture=more-agents", async (page) => {
  await openBoard(page, "Agents");
  const board = page.getByRole("list", { name: "Coding agents" });
  for (const words of [/shop · Copilot/, /site · OpenCode/, /Which links should it have\?/]) if (!(await board.getByText(words).count())) return `not on the board: ${words}`;
  if ((await page.getByRole("region").filter({ hasText: "Which links" }).count()) !== 0) return "a question that can't be answered here has a card";
  const ask = page.getByRole("region", { name: /shop asks for permission/ });
  if (!/\+ {2}if \(!user\) return null/.test(await ask.innerText())) return "doesn't show the whole change";
  await ask.getByRole("button", { name: "Allow once" }).click();
  await ask.waitFor({ state: "detached" });
  await page.getByRole("button", { name: "Connect Copilot" }).click();
  await page.getByText("Works in Copilot sessions you start from now on. Restart the ones already open.").waitFor();
  // Said until a newer session is heard, not only until the board closes.
  await openBoard(page, "Home");
  await openBoard(page, "Agents");
  if (!(await page.getByText(/Works in Copilot sessions/).count())) return "stops saying that open sessions need a restart";
  await page.evaluate(() => window.__aruEmit("settings:changed", ["agents.copilot_fresh", "0"]));
  await page.getByText(/Works in Copilot sessions/).waitFor({ state: "detached" });
  if (!(await page.getByRole("button", { name: "Connect OpenCode" }).count())) return "OpenCode isn't offered";
  if (!(await board.getByText(/blog · Kilo/).count())) return "not on the board: Kilo";
  const kilo = page.getByRole("region", { name: /blog asks for permission/ });
  if (!/rm -r drafts/.test(await kilo.innerText())) return "doesn't show Kilo's command";
  await kilo.getByRole("button", { name: "Deny" }).click();
  await kilo.waitFor({ state: "detached" });
  await page.getByRole("button", { name: "Connect Kilo" }).click();
  await page.getByText("Works in Kilo sessions you start from now on.").waitFor();
  const agy = page.getByRole("region", { name: /garden asks for permission/ });
  if (!/Tomatoes by the wall/.test(await agy.innerText()) || !(await agy.getByRole("button", { name: "Answer in Antigravity" }).count())) return "doesn't show Antigravity's file, or where else to answer";
  await agy.getByRole("button", { name: "Allow once" }).click();
  await agy.waitFor({ state: "detached" });
  await page.getByRole("button", { name: "Connect Antigravity" }).click();
  await page.getByText("Works in Antigravity sessions you start from now on.").waitFor();
  return "";
});

// P05: when one request goes away, the next moves up under the pointer. The
// second half of a double click must not answer that one (issue #727).
await scenario("P05-double-click-answers-one", "w=notch&fixture=more-agents", async (page) => {
  await openBoard(page, "Agents");
  await page.getByRole("region", { name: /blog asks for permission/ }).waitFor();
  const second = await page.evaluate(async () => {
    const allow = (who) => [...document.querySelectorAll("section.ask")].find((s) => s.getAttribute("aria-label").startsWith(who))?.querySelector(".ask-btns .primary");
    allow("shop").click();
    const end = performance.now() + 5000;
    while (allow("shop") && performance.now() < end) await new Promise((r) => setTimeout(r, 5));
    if (allow("shop")) return "the first request is still there";
    if (allow("blog").getBoundingClientRect().height < 1) return "the second request isn't on screen";
    allow("blog").click();
    return "";
  });
  if (second) return second;
  await page.waitForTimeout(300);
  const kilo = page.getByRole("region", { name: /blog asks for permission/ });
  if (!(await kilo.count())) return "one double click answered two requests";
  await kilo.getByRole("button", { name: "Allow once" }).click(); // waits until it can be pressed
  await kilo.waitFor({ state: "detached" });
  return "";
});

// P07: someone new who uses Codex and Copilot is offered those before any
// session is open, on the board and in the tour. (Only Claude Code was.)
await scenario("P07-connect-before-a-session", "w=notch&fresh&here=codex,copilot", async (page) => {
  await openBoard(page, "Agents");
  await page.getByRole("button", { name: "Connect Codex" }).click();
  await page.getByText(/One step left: start a new Codex session/).waitFor();
  if (!(await page.getByRole("button", { name: "Connect Copilot" }).count())) return "Copilot isn't offered";
  return (await page.getByRole("button", { name: "Connect Claude Code" }).count()) ? "offers Claude Code, which isn't on this computer" : "";
});

await scenario("P07-connect-in-the-tour", "fresh&here=codex,copilot,opencode,kilo,antigravity,claude", async (page) => {
  // The first screen, before anything is pressed.
  await page.getByRole("dialog", { name: "Connect your coding agents to Aru" }).waitFor({ timeout: 3000 });
  for (const name of ["Claude Code", "Codex", "Copilot", "OpenCode", "Antigravity"]) if (!(await page.getByRole("button", { name: `Connect ${name}`, exact: true }).count())) return `${name} isn't offered`;
  await page.getByRole("button", { name: "Connect Kilo" }).click();
  await page.getByText(/Works in Kilo sessions/).waitFor();
  await page.getByRole("button", { name: "Connect Claude Code" }).click();
  await page.getByRole("listitem").filter({ hasText: "Claude Code" }).getByText("Connected").waitFor({ timeout: 3000 });
  return "";
});

// Without an agent the tour starts at the notch, as it always did.
await scenario("P07-tour-without-agents", "fresh&here=", async (page) => {
  await page.getByRole("dialog", { name: "Aru lives at the top of your screen" }).waitFor({ timeout: 3000 });
  await page.locator(".tour-dots button").last().click();
  return (await page.getByRole("button", { name: "Connect Claude Code" }).count()) ? "" : "Claude Code isn't offered at the end either";
});

// P06: Claude Code's sessions show without connecting it, called what the
// Claude app calls them, and the list says what it can't see.
await scenario("P06-claude-without-setup", "w=notch&fixture=claude-files", async (page) => {
  await openBoard(page, "Agents");
  const board = page.getByRole("list", { name: "Coding agents" });
  for (const words of [/Project thread/, /Claude in website/, /Plan the garden/, /Claude chat/, /shop · Claude/, /Waiting for your next message/]) if (!(await board.getByText(words).count())) return `not on the board: ${words}`;
  if (/scratch/i.test(await board.innerText())) return "shows a made-up folder name";
  if (!(await page.getByRole("button", { name: "Connect Claude Code" }).count())) return "connecting isn't offered";
  if (!(await page.getByText(/Conversations in the cloud don't show here/).count())) return "doesn't say what it can't see";
  return "";
});

await scenario("P06-claude-connected-before", "w=notch&fixture=claude-connected", async (page) => {
  await openBoard(page, "Agents");
  const offer = page.getByText("Allow or Deny Claude Code's requests here too.");
  if (!(await offer.count())) return "answering is off, and nothing says so";
  await page.getByRole("button", { name: "Turn on", exact: true }).click();
  await page.evaluate(() => window.__aruEmit("settings:changed", ["agents.approve", "1"]));
  await page.clock.runFor(500);
  return (await offer.count()) ? "still offered once it's on" : "";
});

// P08: a dash for Claude's limit says why.
await scenario("P08-claude-limit-missing", "w=notch&fixture=claude-limit-old", async (page) => {
  await openBoard(page, "Home");
  const why = page.getByText("Updates when you use Claude Code.");
  if (!(await why.count())) return "dashes, and no reason";
  await page.screenshot({ path: `${OUT}/claude-limit-missing.png` });
  const cut = await why.evaluate((el) => { const b = el.closest(".bay"); return b.scrollHeight > b.clientHeight + 1; });
  return cut ? "the reason doesn't fit its tile" : "";
});

// T00: start, pause, resume and stop a timer.
await scenario("T00-timer-controls", "w=notch", async (page) => {
  await openBoard(page, "Timers");
  for (const value of ["-1", "0.001", "1441", "1.2.3"]) {
    await page.getByLabel("Custom minutes").fill(value);
    if (await page.getByLabel("Start custom countdown").isEnabled()) return "accepted invalid countdown " + value;
  }
  await page.getByLabel("Custom minutes").fill("7");
  await page.getByRole("button", { name: "Start custom countdown" }).click();
  await page.waitForTimeout(300);
  const stops = page.getByRole("button", { name: /^Stop / });
  const n = await stops.count();
  if (n !== 3) return `expected 3 running timers, saw ${n}`;
  const body = page.locator(".board-body");
  await body.getByRole("button", { name: "Pause", exact: true }).first().click();
  await page.waitForTimeout(200);
  if (!(await body.getByRole("button", { name: "Resume", exact: true }).count())) return "pause didn't show Resume";
  await body.getByRole("button", { name: "Resume", exact: true }).first().click();
  await stops.last().click();
  await page.waitForTimeout(200);
  if ((await stops.count()) !== 2) return "stop didn't remove the timer";
  return "";
});

// T02 (issue #106): your own Pomodoro lengths, from typing to the break.
await scenario("T02-pomodoro-lengths", "w=notch", async (page) => {
  await openBoard(page, "Timers");
  const body = page.locator(".board-body");
  // The demo starts with a Pomodoro running.
  await body.getByRole("button", { name: "Stop Deep work" }).click();
  const start = body.getByRole("button", { name: "Start focus" });
  const focus = body.getByLabel("Focus minutes");
  const rest = body.getByLabel("Break minutes");
  if ((await focus.inputValue()) !== "25" || (await rest.inputValue()) !== "5") return "the usual 25 and 5 aren't there to begin with";
  for (const bad of ["0", "181", "2.5"]) {
    await focus.fill(bad);
    if (await start.isEnabled()) return `offers to start with "${bad}" minutes`;
  }
  await focus.press("Tab");
  if ((await focus.inputValue()) !== "25") return "leaving a wrong length doesn't go back to the saved one";
  // As a person does it: click the number and type another.
  for (const [field, text] of [[focus, "50"], [rest, "10"]]) {
    await field.click();
    await page.keyboard.type(text);
    if ((await field.inputValue()) !== text) return `typing ${text} gives ${await field.inputValue()}`;
  }
  await page.screenshot({ path: `${OUT}/pomodoro-lengths.png` });
  await start.click();
  await body.getByText("Focus · 0 cycles done").waitFor();
  const t = () => page.evaluate(async () => (await window.__TAURI_INTERNALS__.invoke("timers_list")).find((x) => x.kind === "focus" || x.kind === "break"));
  const running = await t();
  if (running.duration_ms !== 50 * 60000) return `focus lasts ${running.duration_ms / 60000} min, not 50`;
  await page.evaluate((id) => window.__aruFinishTimer(id), running.id);
  await body.getByText("Break · 1 cycle done").waitFor();
  const broke = (await t()).duration_ms;
  if (broke !== 10 * 60000) return `the break lasts ${broke / 60000} min, not 10`;
  await body.getByRole("button", { name: /^Stop Focus/ }).click();
  await start.waitFor();
  return (await focus.inputValue()) === "50" && (await rest.inputValue()) === "10" ? "" : "the lengths weren't kept for next time";
});

// W04 (issue #4): all 12 hours fit the Weather board, in °C and °F, and a
// burst of wheel input doesn't move the board.
for (const unit of ["C", "F"]) {
  await scenario(`W04-weather-hours-${unit}`, "w=notch", async (page) => {
    await openBoard(page, "Weather");
    if (unit === "F") await page.getByRole("button", { name: "°F", exact: true }).click();
    await page.waitForTimeout(200);
    const m = await page.evaluate(() => {
      const u = document.querySelector(".wp-hours");
      return u && { n: u.children.length, sw: u.scrollWidth, cw: u.clientWidth, tab: u.tabIndex };
    });
    if (!m) return "hourly strip not found";
    if (m.n !== 12) return `expected 12 hours, saw ${m.n}`;
    if (m.sw > m.cw + 1) return `hours overflow: ${m.sw}px content in ${m.cw}px`;
    const box = await page.locator(".wp-hours").boundingBox();
    await page.mouse.move(box.x + box.width / 2, box.y + box.height / 2);
    for (let i = 0; i < 20; i++) await page.mouse.wheel(0, 400);
    await page.waitForTimeout(200);
    const moved = await page.evaluate(() => document.querySelector(".board-body").scrollTop + window.scrollY);
    return moved ? `wheel input scrolled the board by ${moved}px` : "";
  });
}

// F01: fresh install, skip the tour: no email prompt; a timer starts.
// N01: the notch style switches on Home, each off until switched on. Open on click: hovering the pill
// (Rust's notch:nudge) makes it wiggle instead of opening. Colour wave: the
// light layer appears, moves only while the board is open, stays outside the
// hover area and takes no pointer.
await scenario("N01-click-open-and-colour-wave", "w=notch", async (page) => {
  await openBoard(page);
  for (const name of ["Open on click", "Colour wave", "Hide in screen sharing"]) {
    const sw = page.getByRole("switch", { name });
    if (!(await sw.count())) return `no "${name}" switch on Home`;
    if ((await sw.getAttribute("aria-checked")) !== "false") return `"${name}" should start off`;
    await sw.click();
    if ((await sw.getAttribute("aria-checked")) !== "true") return `"${name}" didn't switch on`;
  }
  const open = await page.evaluate(() => {
    const w = document.querySelector(".wave");
    return w && { live: w.classList.contains("live"), events: getComputedStyle(w).pointerEvents };
  });
  if (!open) return "no colour wave while the board is open";
  if (!open.live) return "colour wave still while the board is open";
  if (open.events !== "none") return "colour wave takes the pointer";
  // Beside another notch app (Numa) the faces line up with the edge; the
  // wave must still fill the housing on either side.
  for (const side of ["right", "left"]) {
    const fill = await page.evaluate((side) => {
      const shell = document.querySelector(".shell");
      const before = shell.className;
      shell.classList.add("beside", `beside-${side}`, "edge");
      const w = document.querySelector(".wave").getBoundingClientRect().width;
      const s = shell.clientWidth; // inside the border, like the wave
      shell.className = before;
      return { w, s };
    }, side);
    if (Math.abs(fill.w - fill.s) > 1) return `colour wave is ${Math.round(fill.w)}px wide in a ${Math.round(fill.s)}px housing beside Numa (${side})`;
  }
  await page.evaluate(() => window.__aruEmit("notch:hover", false));
  await page.waitForTimeout(400);
  if (await page.locator(".wave.live").count()) return "colour wave keeps moving on the idle pill";
  await page.evaluate(() => window.__aruEmit("notch:nudge", true));
  await page.waitForTimeout(100);
  if (!(await page.locator(".hang.pill.nudge").count())) return "hovering in click mode doesn't nudge the pill";
  if (!(await page.locator(".wave.live").count())) return "colour wave doesn't wake on the nudge";
  if (!/Click to open/.test((await page.locator(".shell").getAttribute("title")) ?? "")) return "pill tooltip doesn't say Click to open";
  await page.evaluate(() => window.__aruEmit("notch:nudge", false));
  await page.waitForTimeout(100);
  if (await page.locator(".hang.nudge").count()) return "nudge stays after the pointer leaves";
  return "";
});

// N02: the pill is on screen all day, so it may only redraw when its picture
// changes; with nobody there it holds still, and in battery saver only text
// that has to crawl still moves.
await scenario("N02-pill-redraws", "w=notch", async (page) => {
  const set = (key, value) => page.evaluate(([key, value]) => window.__TAURI_INTERNALS__.invoke("settings_set", { key, value }), [key, value]);
  await page.evaluate(() => {
    window.__n = { frames: 0, draws: 0, lamp: 0 };
    const raf = window.requestAnimationFrame;
    window.requestAnimationFrame = (f) => (window.__n.frames++, raf(f));
    const clear = CanvasRenderingContext2D.prototype.clearRect;
    CanvasRenderingContext2D.prototype.clearRect = function (...a) {
      if (this.canvas.closest?.(".pill-face")) window.__n.draws++;
      return clear.apply(this, a);
    };
    new MutationObserver((m) => (window.__n.lamp += m.filter((x) => x.target.matches?.(".pill-lamp")).length)).observe(document.body, { subtree: true, attributes: true, attributeFilter: ["style"] });
  });
  const over3s = async () => {
    await page.clock.runFor(1500);
    await page.waitForTimeout(100); // the browser tells a new sign its size in its own time
    await page.evaluate(() => Object.assign(window.__n, { frames: 0, draws: 0, lamp: 0 }));
    await page.clock.runFor(3000);
    return page.evaluate(() => ({ ...window.__n }));
  };
  await set("message.text", "HELLO");
  await set("message.on", "1");
  for (const effect of ["rainbow", "pulse", "scroll", "bounce"]) {
    await set("message.effect", effect);
    const n = await over3s();
    if (n.draws < 20) return `${effect} hardly moves: ${n.draws} pictures in 3 s`;
    if (n.frames > n.draws * 1.15 + 2) return `${effect} asks for ${n.frames} frames to draw ${n.draws} pictures`;
  }
  if (!(await over3s()).lamp) return "the lamp doesn't breathe while an agent waits";
  await page.evaluate(() => window.__aruEmit("notch:resting", true));
  const still = await over3s();
  if (still.draws || still.lamp) return `nobody there, yet ${still.draws} pictures and ${still.lamp} lamp steps in 3 s`;
  // Behind a game or a film the pill is out of sight, lamp and all.
  await page.evaluate(() => (window.__aruEmit("notch:resting", false), window.__aruEmit("notch:fullscreen", true)));
  const hidden = await over3s();
  if (hidden.draws || hidden.lamp) return `tucked away, yet ${hidden.draws} pictures and ${hidden.lamp} lamp steps in 3 s`;
  await page.evaluate(() => window.__aruEmit("notch:fullscreen", false));
  if (!(await over3s()).lamp) return "back in sight, the lamp doesn't breathe again";
  await page.evaluate(() => window.__aruEmit("notch:resting", true));
  // The readings still take turns then, but don't roll in: that was 16 drawings of the whole notch each time.
  const rolls = () => page.locator(".pill-led").evaluate((e) => getComputedStyle(e).animationName !== "none");
  await set("message.on", "0");
  const rolling = await rolls();
  await page.evaluate(() => window.__aruEmit("notch:resting", false));
  if (rolling || !(await rolls())) return rolling ? "nobody there, yet each new reading rolls in" : "readings no longer roll in";
  await set("message.on", "1");
  // Battery saver: the notch hears of it with the next machine reading.
  await page.evaluate(() => {
    const t = window.__TAURI_INTERNALS__;
    const ask = t.invoke;
    t.invoke = async (cmd, ...a) => (cmd === "stats_now" ? { ...(await ask(cmd, ...a)), saver: true } : ask(cmd, ...a));
  });
  await page.clock.runFor(61_000);
  await set("message.effect", "rainbow");
  if ((await over3s()).draws) return "a short rainbow keeps moving in battery saver";
  await set("message.text", "A LONG MESSAGE THAT HAS TO CRAWL TO BE READ");
  if (!(await over3s()).draws) return "text too long for the pill doesn't crawl in battery saver, so it can't be read";
  await set("message.on", "0");
  await openBoard(page, "Now playing");
  await page.clock.runFor(1500);
  const gliding = await page.evaluate(() => document.getAnimations().filter((a) => a.effect?.target?.closest?.(".np-bar")).length);
  return gliding ? "the song's bar never stops gliding, which redraws the whole notch 60 times a second" : "";
});

// X01: Settings, Features. A panel or tool switched off disappears from the
// Apps grid, the bottom row, the Tools panel and the command bar; the rest stay.
await scenario("X01-features-off", "w=notch", async (page) => {
  await page.evaluate(() => window.__TAURI_INTERNALS__.invoke("settings_set", { key: "features.off", value: JSON.stringify(["panel.weather", "panel.cloud", "tool.text-grab"]) }));
  await openBoard(page);
  await page.locator("button.apps-btn").click();
  const tiles = await page.locator(".apps-grid .app-tile").allInnerTexts();
  if (tiles.some((t) => t.trim() === "Weather")) return "Weather still in Apps after switching it off";
  if (!tiles.some((t) => t.trim() === "Timers")) return "a panel that's still on went missing";
  await page.locator(".apps-grid .app-tile", { hasText: "Tools" }).first().click();
  await page.waitForTimeout(300);
  const tools = await page.locator(".board-body").innerText();
  if (/Text grab/i.test(tools)) return "Text grab still in Tools after switching it off";
  if (/Cloud tasks/i.test(tools)) return "a tile for a panel that's off is still in Tools";
  if (!/World clock/i.test(tools)) return "a tool that's still on went missing";
  return "";
});

// EM1: Windows takes milliseconds to draw each emoji the first time, so the
// first ones show before the rest are ready, and nothing is missing at the end.
await scenario("EM1-emoji-show-early", "w=notch", async (page) => {
  await openBoard(page);
  await page.evaluate(() => {
    const read = CanvasRenderingContext2D.prototype.getImageData;
    window.__reads = 0;
    CanvasRenderingContext2D.prototype.getImageData = function (...a) {
      window.__reads++;
      for (const end = performance.now() + 4; performance.now() < end; );
      return read.apply(this, a);
    };
    new MutationObserver(() => (window.__first ??= document.querySelector(".emo-grid button") && window.__reads)).observe(document.body, { childList: true, subtree: true });
  });
  const ready = () => page.locator('.emo-grid[aria-busy="false"]').waitFor({ timeout: 10_000 });
  await page.locator("button.apps-btn").click();
  await page.locator(".apps-grid .app-tile", { hasText: "Emoji" }).click();
  await ready();
  const [first, reads] = await page.evaluate(() => [window.__first, window.__reads]);
  const cells = page.locator(".emo-grid button");
  const smileys = await cells.count();
  if (smileys < 100) return `only ${smileys} smileys`;
  if (!(first < reads / 4)) return `${first} of ${reads} emoji were checked before any showed`;
  // Windows' emoji are a third wider than their font size: still no sideways
  // scrolling. A box stands in for that font.
  const wide = await page.addStyleTag({ content: ".emo-grid button { font-size: 0 } .emo-grid button::before { content: ''; width: 36px; height: 26px }" });
  if (await page.locator(".emo-grid").evaluate((e) => e.scrollWidth > e.clientWidth)) return "wide emoji make the grid scroll sideways";
  await wide.evaluate((e) => e.remove());
  // Another group half way through: none of the first one's are left.
  await page.locator('.emo-groups [aria-label="People"]').click();
  await page.locator('.emo-groups [aria-label="Food"]').click();
  await ready();
  if ((await cells.first().getAttribute("aria-label")) !== "Copy grapes") return "Food doesn't start with grapes";
  if (await page.locator('.emo-grid [aria-label="Copy waving hand"]').count()) return "People are left in Food";
  await page.locator('.emo-groups [aria-label="Flags"]').focus();
  await page.keyboard.press("Shift+Tab");
  const tip = await page.evaluate(() => getComputedStyle(document.activeElement, "::before").content);
  if (tip !== '"Symbols"') return `the keyboard gets no name for a group (${tip})`;
  await page.screenshot({ path: `${OUT}/emoji.png` });
  await page.locator(".emo .field").fill("qqqqq");
  await page.getByText("No emoji match").waitFor({ timeout: 3000 });
  await page.locator(".emo .field").fill("fire");
  await page.locator('.emo-grid [aria-label="Copy fire"]').waitFor({ timeout: 3000 });
});

// EM2: skin tones, characters, text faces, and search by meaning with a typo,
// in the panel and in the command bar.
await scenario("EM2-emoji-more", "w=notch", async (page) => {
  await openBoard(page);
  await page.locator("button.apps-btn").click();
  await page.locator(".apps-grid .app-tile", { hasText: "Emoji" }).click();
  const ready = () => page.locator('.emo-grid[aria-busy="false"]').waitFor({ timeout: 10_000 });
  const cell = (name) => page.locator(`.emo-grid [aria-label="Copy ${name}"]`);
  const group = async (name) => (await page.locator(`.emo-groups [aria-label="${name}"]`).click(), await ready());
  await page.locator('.emo-tone [aria-label="Skin tone"]').click();
  // By keyboard, the button it was opened with gets the focus back.
  await page.locator('.emo-recent [aria-label="Medium"]').focus();
  await page.keyboard.press("Enter");
  if ((await page.evaluate(() => document.activeElement.getAttribute("aria-label"))) !== "Skin tone") return "picking a skin tone loses the keyboard's place";
  await group("People");
  if ((await cell("waving hand").innerText()) !== "👋🏽") return "the chosen skin tone isn't used";
  await cell("handshake").click({ button: "right" });
  if ((await page.locator(".emo-recent button").count()) !== 26) return "a right-click doesn't show every handshake";
  await page.screenshot({ path: `${OUT}/emoji-tones.png` });
  // Esc closes the row and not the panel; Shift+Enter opens it.
  const versions = page.locator(".emo-recent.all");
  await page.keyboard.press("Escape");
  if (await versions.count()) return "Esc doesn't close every version of an emoji";
  await cell("waving hand").focus();
  await page.keyboard.press("Shift+Enter");
  await page.waitForTimeout(100);
  if (!(await versions.evaluate((e) => e.contains(document.activeElement)))) return "Shift+Enter doesn't go to every version";
  await page.keyboard.press("Escape");
  if ((await versions.count()) || !(await cell("waving hand").evaluate((e) => e === document.activeElement))) return "Esc doesn't go back to the emoji";
  await group("Characters");
  if ((await cell("infinity").innerText()) !== "∞") return "no infinity sign in Characters";
  await group("Text faces");
  if (!(await cell("shrug").count())) return "no shrug in Text faces";
  if (await page.locator(".emo-grid button").evaluateAll((all) => all.some((b) => b.scrollWidth > b.clientWidth + 1))) return "a text face is wider than its cell";
  await page.screenshot({ path: `${OUT}/emoji-faces.png` });
  // U+0379 doesn't exist, so every font lacks it. The others are box-shaped.
  const boxed = await page.evaluate(async () => {
    const { drawable } = await import("/src/lib/emoji.ts");
    return ["\u0379", "□", "█", "▢", "☐"].filter((c) => !drawable({ unicode: c, label: "", text: true })).join();
  });
  if (boxed !== "\u0379") return `hidden as empty boxes: "${boxed}"`;
  await page.locator(".emo .field").fill("happy brithday");
  await ready();
  if ((await page.locator(".emo-grid button").first().innerText()) !== "🎂") return "'happy brithday' doesn't find the cake first";
  await cell("birthday cake").click();
  await page.locator(".emo .field").fill("");
  if ((await page.locator(".emo-recent button").first().innerText()) !== "🎂") return "a picked emoji isn't in Recent";
});

// D01: the bottom row. The usual panels sit in it, the others are one click
// away behind More, and a row someone chose is left alone.
await scenario("D01-bottom-row", "w=notch", async (page) => {
  const save = (value) => page.evaluate((v) => window.__TAURI_INTERNALS__.invoke("settings_set", { key: "dock.pins", value: v }), value);
  const names = (sel) => page.locator(sel).evaluateAll((els) => els.map((e) => e.getAttribute("aria-label")));
  await openBoard(page);
  const row = await names(".dock-btn");
  const more = page.locator(".dock-more");
  await more.hover();
  await page.clock.runFor(200);
  const rest = await names(".more-btn");
  await page.locator("button.apps-btn").click();
  const all = await page.locator(".apps-grid .app-tile span").allInnerTexts();
  await page.locator("button.apps-btn").click();
  if (row.length > 13) return `${row.length} icons in the usual row`;
  if ([...row, ...rest].sort().join() !== [...all].sort().join()) return "the row and More together don't hold every panel once";
  await page.clock.runFor(400);
  if (await page.locator(".more-line").count()) return "More stayed open after the pointer left";
  // Pointing, then one click. A click on More itself mustn't close it.
  await more.hover();
  await page.clock.runFor(200);
  await more.click();
  if (!(await page.locator(".more-line").count())) return "clicking More closed what pointing had opened";
  await page.screenshot({ path: `${OUT}/bottom-row-more.png` });
  await page.locator(".more-btn", { hasText: "Emoji" }).click();
  if ((await page.locator(".board-title h1").innerText()) !== "Emoji") return "a panel behind More didn't open in one click";
  if (await page.locator(".more-line").count()) return "More stayed open after picking";
  // Keyboard: Enter opens, Esc closes and keeps the place.
  await more.focus();
  await page.keyboard.press("Enter");
  if (!(await page.locator(".more-line").count())) return "Enter on More does nothing";
  await page.keyboard.press("Tab");
  await page.keyboard.press("Escape");
  if (await page.locator(".more-line").count()) return "Esc doesn't close More";
  if (!(await more.evaluate((e) => e === document.activeElement))) return "Esc lost the keyboard's place";
  // A chosen row keeps its panels and order.
  await save(JSON.stringify({ v: 1, ids: ["home", "money", "mail", "agents"] }));
  await page.waitForTimeout(100);
  if ((await names(".dock-btn")).join() !== "Home,Money,Mail,Agents") return "a chosen row was changed";
  await save("");
  await page.waitForTimeout(100);
  if ((await names(".dock-btn")).length !== all.length || (await more.count())) return "Show every panel no longer shows every panel";
  return "";
});

// D03: the notch stays in sight while it's moved along the top edge. In
// 0.3.26 a style meant for a carried icon hid all of it until it was let go.
await scenario("D03-move-notch", "w=notch", async (page) => {
  const seen = () => page.evaluate(() => [".shell", ".pill-face"].filter((s) => !document.querySelector(s)?.checkVisibility({ opacityProperty: true, visibilityProperty: true })));
  await page.locator(".pill-face").waitFor();
  const b = await page.locator(".shell").boundingBox();
  const [x, y] = [b.x + b.width / 2, b.y + 14];
  await page.mouse.move(x, y);
  await page.mouse.down();
  await page.mouse.move(x + 40, y, { steps: 5 });
  if (!(await page.locator(".hang.carried").count())) return "the notch was never picked up";
  const gone = await seen();
  await page.screenshot({ path: `${OUT}/move-notch.png` });
  await page.mouse.up();
  if (gone.length) return `invisible while it's moved: ${gone}`;
  return "";
});

// D02: icons are carried between the row and More. The gap is where the icon
// lands, a drag never opens a panel, Esc undoes it, and it's all remembered.
await scenario("D02-arrange-row", "w=notch", async (page) => {
  const names = (sel) => page.locator(sel).evaluateAll((els) => els.map((e) => e.getAttribute("aria-label")));
  const mid = async (sel) => {
    const b = await page.locator(sel).boundingBox();
    return [b.x + b.width / 2, b.y + b.height / 2];
  };
  const saved = () => page.evaluate(() => window.__TAURI_INTERNALS__.invoke("settings_all").then((s) => s["dock.pins"]));
  const settled = () => page.waitForFunction(() => !document.querySelector(".carry"), null, { timeout: 3000 });
  await openBoard(page);
  await page.locator(".dock-more").hover();
  await page.clock.runFor(200);
  // Out of More, onto Calendar's place.
  await page.mouse.move(...(await mid('.more-btn[aria-label="AI usage"]')));
  await page.mouse.down();
  await page.mouse.move(...(await mid('.dock-btn[aria-label="Calendar"]')), { steps: 8 });
  await page.waitForTimeout(350);
  await page.screenshot({ path: `${OUT}/bottom-row-carry.png` });
  const off = await page.evaluate(() => {
    const [a, b] = [".carry", ".carried"].map((s) => document.querySelector(s).getBoundingClientRect());
    return Math.abs(a.left + a.width / 2 - b.left - b.width / 2);
  });
  if (off > 24) return `the gap is ${Math.round(off)} px from the icon being carried`;
  await page.mouse.up();
  await settled();
  let row = await names(".dock-btn");
  if (!row.includes("AI usage") || Math.abs(row.indexOf("AI usage") - row.indexOf("Calendar")) !== 1) return `landed in the wrong place: ${row}`;
  if ((await names(".more-btn")).includes("AI usage")) return "still behind More as well";
  if ((await page.locator(".board-title h1").innerText()) !== "Home") return "letting go opened a panel";
  // Into More, at a chosen place.
  await page.mouse.move(...(await mid('.dock-btn[aria-label="Weather"]')));
  await page.mouse.down();
  await page.mouse.move(...(await mid('.more-btn[aria-label="Volume"]')), { steps: 8 });
  await page.mouse.up();
  await settled();
  const more = await names(".more-btn");
  if (more.indexOf("Weather") !== more.indexOf("Volume") - 1) return `Weather isn't where it was dropped behind More: ${more}`;
  const kept = await saved();
  if (!/"more":\[.*"weather","volume"/.test(kept) || !/"ai"/.test(kept)) return `saved ${kept}`;
  // Home never leaves the row; Esc puts an icon back.
  await page.mouse.move(...(await mid('.dock-btn[aria-label="Home"]')));
  await page.mouse.down();
  await page.mouse.move(...(await mid('.more-btn[aria-label="Volume"]')), { steps: 8 });
  if (!(await names(".dock-btn")).includes("Home")) return "Home could be carried out of the row";
  await page.keyboard.press("Escape");
  await settled();
  await page.mouse.up();
  if ((await saved()) !== kept) return "Esc didn't undo the drag";
  // A press that barely moves is still a click.
  await page.mouse.move(...(await mid('.dock-btn[aria-label="Mail"]')));
  await page.mouse.down();
  await page.mouse.move(...(await mid('.dock-btn[aria-label="Mail"]')).map((v) => v + 2));
  await page.mouse.up();
  if ((await page.locator(".board-title h1").innerText()) !== "Mail") return "a click with a small wobble didn't open the panel";
  // Everything in the row: More comes back as a place to drop.
  await page.evaluate(() => window.__TAURI_INTERNALS__.invoke("settings_set", { key: "dock.pins", value: "" }));
  await page.waitForTimeout(150);
  const [nx, ny] = await mid('.dock-btn[aria-label="News"]');
  await page.mouse.move(nx, ny);
  await page.mouse.down();
  await page.mouse.move(nx, ny - 60, { steps: 6 });
  await page.waitForTimeout(100);
  await page.mouse.move(nx, ny - 45, { steps: 2 });
  await page.mouse.up();
  await settled();
  if ((await names(".more-btn")).join() !== "News") return "couldn't start a new More from a full row";
  return "";
});

await scenario("F01-fresh-skip-tour", "fresh", async (page) => {
  const skip = page.getByRole("button", { name: /Skip tour/ });
  if (!(await skip.count())) return "tour not shown on a fresh install";
  await skip.click();
  await page.clock.runFor(5000);
  await page.waitForTimeout(300);
  if (await page.getByRole("dialog").count()) return "a dialog appeared after skipping the tour";
  if (await page.getByText(/app password|add (an )?email|sign in to/i).count()) return "an email sign-in prompt appeared after skipping the tour";
  return "";
});
// F03: the notch waves until it has been opened, and not after.
await scenario("F03-tour-stops-waving", "fresh&here=", async (page) => {
  await page.getByRole("button", { name: /Skip tour/ }).waitFor({ timeout: 3000 });
  await page.evaluate(() => {
    const t = window.__TAURI_INTERNALS__, real = t.invoke;
    window.waves = 0;
    t.invoke = (cmd, args, ...rest) => { if (args?.event === "notch:alert") window.waves++; return real(cmd, args, ...rest); };
  });
  const waves = async () => { await page.evaluate(() => { window.waves = 0; }); await page.clock.runFor(14_000); return page.evaluate(() => window.waves); };
  await page.getByRole("button", { name: "Next", exact: true }).click();
  if (!(await waves())) return "it never waves";
  await page.evaluate(() => window.__aruEmit("tour:notch-opened", null));
  await page.getByText("You opened it").waitFor({ timeout: 3000 });
  return (await waves()) ? "still says Hover me after it was opened" : "";
});
// F02: a button on the notch opens what it names, without an account, and
// the tour gets out of its way.
await scenario("F02-new-event-over-tour", "fresh", async (page) => {
  await page.getByRole("button", { name: /Skip tour/ }).waitFor({ timeout: 3000 });
  await page.evaluate(() => window.__aruEmit("navigate", "calendar:new"));
  await page.getByRole("dialog", { name: "New event" }).waitFor({ timeout: 3000 });
  return (await page.locator(".tour").count()) ? "the tour still covers the new event" : "";
});

// G01: Sign in with Google from nothing. The notch offers it, the main window
// goes straight to Google's page, and the key landing in Downloads is enough
// to finish. An account already set up needs no key, and an API Google left
// off gets its one last step.
await scenario("G01-google-on-the-notch", "w=notch&fresh", async (page) => {
  await page.evaluate(() => window.__aruEmit("notch:hover", true));
  await page.clock.runFor(1500);
  const bay = page.getByRole("button", { name: /^Mail/ }).filter({ hasText: "Sign in with Google" }).first();
  if (!(await bay.locator(".gline svg").count())) return "Home doesn't offer Sign in with Google";
  await bay.click();
  await page.clock.runFor(1500);
  const button = page.getByRole("button", { name: "Sign in with Google", exact: true });
  await button.waitFor({ timeout: 3000 });
  return (await page.getByRole("button", { name: "Other email" }).count()) ? "" : "no way in for other mail";
});
await scenario("G01-google-first-time", "fresh", async (page) => {
  await page.getByRole("button", { name: /Skip tour/ }).click();
  await page.evaluate(() => window.__aruEmit("navigate", "setup:google"));
  await page.getByText("Waiting for the download").waitFor({ timeout: 3000 });
  await page.evaluate(() => { window.__aruKeyDownloaded = true; window.__aruApisOff = true; });
  await page.clock.runFor(2000);
  // Whose key it is, is asked; "no" goes on waiting.
  if (await page.getByText("One last press").count()) return "used a key from Downloads without asking";
  await page.getByText("client_secret_1-a").waitFor({ timeout: 3000 });
  await page.getByRole("button", { name: "No, wait for mine" }).click();
  await page.clock.runFor(3000);
  if (await page.getByRole("button", { name: "Yes, use it" }).count()) return "asked again about a key they said no to";
  await page.getByRole("button", { name: "Cancel", exact: true }).click();
  await page.getByRole("button", { name: "Sign in with Google", exact: true }).click();
  await page.clock.runFor(2000);
  await page.getByRole("button", { name: "Yes, use it" }).click();
  await page.getByText("One last press").waitFor({ timeout: 3000 });
  await page.evaluate(() => { window.__aruApisOff = false; });
  await page.getByRole("button", { name: "Done", exact: true }).click();
  await page.getByText("you@gmail.com is connected").waitFor({ timeout: 3000 });
  return "";
});
await scenario("G01-google-in-settings", "", async (page) => {
  await page.evaluate(() => window.__aruEmit("navigate", "settings"));
  const button = page.getByRole("button", { name: "Sign in with Google", exact: true });
  await button.click();
  await page.waitForTimeout(300);
  return (await page.getByText("Waiting for the download").count()) ? "asked for a new key although one is saved" : "";
});

// G02: Google's page closed before signing in. Aru can't see that, so there's
// always a way on: Open the page again, Cancel, and the button by itself once
// you're back in the window. A page finished late still counts.
await scenario("G02-google-page-closed", "", async (page) => {
  await page.evaluate(() => { window.__aruClosedGoogle = true; window.__aruEmit("navigate", "settings"); });
  const button = page.getByRole("button", { name: "Sign in with Google", exact: true });
  const again = page.getByRole("button", { name: "Open the page again" });
  const pages = () => page.evaluate(() => window.__aruPages ?? 0);
  await button.click();
  await again.waitFor({ timeout: 3000 });
  await page.screenshot({ path: `${OUT}/google-waiting-back.png` });
  await again.click();
  if ((await pages()) !== 2) return `Open the page again: ${await pages()} pages, not 2`;
  await page.locator(".gbtn + .btn + .btn", { hasText: "Cancel" }).click();
  await button.click();
  await again.waitFor({ timeout: 3000 });
  await page.evaluate(() => { window.dispatchEvent(new Event("blur")); window.dispatchEvent(new Event("focus")); });
  await page.clock.runFor(2500);
  await page.getByText("Not signed in yet.").waitFor({ timeout: 3000 });
  await page.screenshot({ path: `${OUT}/google-came-back.png` });
  await page.evaluate(() => { window.__aruFirst = window.__aruAllow; });
  await button.click();
  if ((await pages()) !== 4) return `the button again: ${await pages()} pages, not 4`;
  await page.evaluate(() => window.__aruFirst());
  await again.waitFor({ state: "detached", timeout: 3000 });
  return "";
});

// U01: Aru's own tooltips. Shown after a short rest, on screen, never in the
// way of a click, and the title is back once the pointer leaves.
await scenario("U01-tooltips", "", async (page) => {
  const inbox = page.locator("nav.rail .rail-btn").first();
  const title = await inbox.getAttribute("title");
  await inbox.hover();
  await page.clock.runFor(1000);
  const tip = page.locator(".tip");
  if (!(await tip.isVisible())) return "no tooltip after resting on a section";
  if ((await tip.innerText()) !== title) return `tooltip says "${await tip.innerText()}", not "${title}"`;
  const next = await page.locator("nav.rail .rail-btn").nth(1).boundingBox();
  const at = await tip.boundingBox();
  if (at.x < next.x + next.width && at.y + at.height > next.y) return "the tooltip covers the next section";
  await page.mouse.move(700, 500);
  if (await tip.isVisible()) return "the tooltip stays after the pointer leaves";
  return (await inbox.getAttribute("title")) === title ? "" : "the title was lost";
});

await scenario("F01-fresh-timer", "w=notch&fresh", async (page) => {
  await openBoard(page, "Timers");
  await page.getByLabel("Custom minutes").fill("5");
  await page.getByRole("button", { name: "Start custom countdown" }).click();
  await page.waitForTimeout(300);
  const n = await page.getByRole("button", { name: /^Stop / }).count();
  return n === 1 ? "" : `expected one visible timer, saw ${n}`;
});

// T01: a timer running out rings (Web Audio notes really start) and the
// notch swings and glows until you look at it. With the sound set to Off
// from the Timers panel, it still flashes but makes no sound. The default
// ring is 3 s and ends by itself; this check picks 30 s to see it repeat.
await scenario("T01-timer-rings", "w=notch", async (page) => {
  await page.evaluate(() => window.__aruFinishTimer(2));
  await page.waitForTimeout(400);
  if (!(await page.locator(".hang.ringing").count())) return "the notch should flash when a timer ends";
  await page.waitForTimeout(3200);
  if (await page.locator(".hang.ringing").count()) return "the default ring should end by itself after 3 s";
  await page.evaluate(() => window.__TAURI_INTERNALS__.invoke("settings_set", { key: "timer.ringSecs", value: "30" }));
  const tea = await page.evaluate(async () => (await window.__TAURI_INTERNALS__.invoke("timer_start", { label: "Tea", kind: "timer", secs: 600 })).at(-1).id);
  await page.evaluate(() => {
    window.__notes = 0;
    const make = AudioContext.prototype.createOscillator;
    AudioContext.prototype.createOscillator = function () {
      window.__notes++;
      return make.call(this);
    };
  });
  await page.evaluate((id) => window.__aruFinishTimer(id), tea);
  await page.waitForTimeout(400);
  if (!(await page.locator(".hang.ringing").count())) return "the notch should flash again for a 30 s ring";
  if (!(await page.getByText("Tea").count())) return "the Timer done peek should name the timer";
  const first = await page.evaluate(() => window.__notes);
  if (first < 1) return "no sound started";
  await page.screenshot({ path: `${OUT}/timer-ringing.png` });
  await page.waitForTimeout(2700);
  if ((await page.evaluate(() => window.__notes)) <= first) return "the chime should repeat while nobody looks";
  await page.evaluate(() => window.__aruEmit("notch:hover", true));
  await page.waitForTimeout(300);
  if (await page.locator(".hang.ringing").count()) return "looking at the notch should stop the ring";
  const stopped = await page.evaluate(() => window.__notes);
  await page.waitForTimeout(2700);
  if ((await page.evaluate(() => window.__notes)) !== stopped) return "the chime kept playing after it was answered";
  // Sound off, from the Timers panel: Bell -> Marimba -> Beeps -> Soft -> Off.
  await page.locator("button.apps-btn").click();
  await page.locator(".apps-grid .app-tile", { hasText: "Timers" }).first().click();
  await page.waitForTimeout(300);
  for (let i = 0; i < 4; i++) await page.getByRole("button", { name: /^Timer sound:/ }).click();
  const label = await page.getByRole("button", { name: /^Timer sound:/ }).getAttribute("aria-label");
  if (!label?.startsWith("Timer sound: Off")) return `expected Off after four clicks, got "${label}"`;
  await page.screenshot({ path: `${OUT}/timer-sound-off.png` });
  await page.evaluate(() => window.__aruEmit("notch:hover", false));
  await page.waitForTimeout(400);
  const before = await page.evaluate(() => window.__notes);
  await page.evaluate(() => window.__aruFinishTimer(1));
  await page.waitForTimeout(500);
  if (!(await page.locator(".hang.ringing").count())) return "with the sound off the notch should still flash";
  if ((await page.evaluate(() => window.__notes)) !== before) return "with the sound off nothing should play";
  return "";
});

// N01: News is off on a fresh install and nothing is followed until the
// user adds a source themselves.
await scenario("N01-news-opt-in", "w=notch&fresh", async (page) => {
  await openBoard(page, "News");
  if (!(await page.getByText("News is off").count())) return "News should start off";
  await page.getByRole("button", { name: "Turn on News" }).click();
  await page.waitForTimeout(200);
  if (await page.locator(".news-src").count()) return "a fresh install follows no sources";
  await page.getByLabel("News site or feed address").fill("riverside.example.com/rss");
  await page.getByLabel("Local news").check();
  await page.getByRole("button", { name: "Add" }).click();
  await page.waitForTimeout(200);
  const n = await page.locator(".news-src").count();
  if (n !== 1) return `expected the one added source, saw ${n}`;
  if ((await page.getByRole("button", { name: "Local" }).getAttribute("aria-pressed")) !== "true") return "source should be marked local";
  await page.screenshot({ path: `${OUT}/news-sources.png` });
  await page.getByRole("button", { name: "Done" }).click();
  await page.waitForTimeout(200);
  return (await page.getByRole("heading", { name: "Local" }).count()) ? "" : "expected the Local list after Done";
});

// "Stay on top of full screen": the pill tucks away until it's switched on on
// Home. A Mac never shows it over another app's full screen, so doesn't offer it.
for (const os of ["windows", "linux"]) await check(`over-fullscreen-${os}`, async (page) => {
  const away = () => page.locator(".hang.away").count();
  const full = async (on) => {
    await page.evaluate((x) => window.__aruEmit("notch:fullscreen", x), on);
    await page.waitForTimeout(400);
  };
  await full(true);
  if (!(await away())) return "the pill should tuck away by default";
  await full(false);
  await openBoard(page);
  await page.screenshot({ path: `${OUT}/home-switches.png` });
  const row = await page.locator(".home-look").evaluate((el) => ({ over: el.scrollWidth > el.clientWidth, tall: el.clientHeight }));
  if (row.over || row.tall > 44) return `the switches don't fit on one line (${JSON.stringify(row)})`;
  await page.getByRole("switch", { name: "Stay on top of full screen" }).click();
  await page.evaluate(() => window.__aruEmit("notch:hover", false));
  await page.waitForTimeout(600);
  await full(true);
  return (await away()) ? "the pill should stay once switched on" : "";
}, "w=notch", undefined, SYSTEMS[os]);
await check("over-fullscreen-mac", async (page) => {
  await openBoard(page);
  return (await page.getByRole("switch", { name: "Stay on top of full screen" }).count()) ? "a Mac shouldn't offer it" : "";
}, "w=notch", undefined, SYSTEMS.mac);

// W01: Windows notifications are off on a fresh install; an alert opens the
// list; an app can be switched off; and one never covers a waiting agent.
await check("W09-whats-running", async (page) => {
  await openBoard(page, "What's running");
  const worth = page.getByRole("region", { name: "Worth a look" });
  await page.screenshot({ path: `${OUT}/whats-running.png` });
  // The name of a part of Windows, somewhere else: that comes first, with why.
  const first = worth.locator(".run-odd").first();
  if (!/svchost/.test(await first.innerText()) || !/isn't in Windows' folder/.test(await first.innerText())) return "the oddest isn't first";
  if ((await worth.locator(".run-odd").count()) !== 3) return "not three to look at";
  if (/\b(virus|safe|spyware)\b/i.test(await page.locator(".board-body").innerText())) return "says what Aru can't know";
  // Knowing one takes it off the list, and it can be put back.
  await worth.locator(".run-odd", { hasText: "Little tool" }).getByRole("button", { name: "I know this one" }).click();
  await page.waitForTimeout(150);
  if ((await worth.locator(".run-odd").count()) !== 2) return "still pointed out after I know this one";
  await worth.getByRole("button", { name: "1 you know" }).click();
  await worth.getByRole("button", { name: "Point it out again" }).click();
  await page.waitForTimeout(150);
  if ((await worth.locator(".run-odd").count()) !== 3) return "not pointed out again";
  // Ending asks first.
  // Three seconds after a look, so the next one comes while it is still asking.
  const looks = () => page.evaluate(() => window.__aruCalls.running_look);
  for (let i = 0, n = await looks(); i < 80 && (await looks()) === n; i++) await page.clock.runFor(100);
  await page.waitForTimeout(100);
  await page.clock.runFor(3000);
  await first.getByRole("button", { name: "End task" }).click();
  if (await page.evaluate(() => window.__aruEnded)) return "ended without asking";
  // Closed and opened again before the second click: that's another one, so it asks again.
  await page.evaluate(() => (window.__aruReopened = true));
  await page.clock.runFor(2500);
  await page.waitForTimeout(200);
  if (!(await first.getByRole("button", { name: "End task" }).count())) return "still sure about one that was opened again";
  await page.evaluate(() => (window.__aruReopened = false));
  await page.clock.runFor(5000);
  await page.waitForTimeout(200);
  await first.getByRole("button", { name: "End task" }).click();
  await first.getByRole("button", { name: "Sure? End it" }).click();
  await page.waitForTimeout(150);
  if (String(await page.evaluate(() => window.__aruEnded)) !== "6660") return "ended something else";
  await page.clock.runFor(1000);
  await page.waitForTimeout(200);
  if (await page.locator(".run-odd", { hasText: "svchost" }).count()) return "the ended one is still listed";
  await page.getByRole("button", { name: "Starts by itself" }).click();
  if (!(await page.getByText("This is Aru's first look").count())) return "the first look calls things new";
  if (await page.getByText("Windows Update").count()) return "Microsoft's own aren't folded away";
  // A search unfolds them, and they can still be folded.
  await page.getByLabel("Search programs").fill("microsoft");
  const fold = page.getByRole("button", { name: /^From Microsoft/ });
  if ((await fold.getAttribute("aria-expanded")) !== "true") return "a search doesn't unfold Microsoft's own";
  await fold.click();
  if ((await fold.getAttribute("aria-expanded")) !== "false") return "can't be folded while searching";
  await page.getByLabel("Search programs").fill("");
  await page.getByRole("button", { name: "Mic, camera, internet" }).click();
  if ((await page.getByRole("region", { name: "Microphone and camera now" }).getByRole("listitem").count()) !== 2) return "microphone and camera use is missing";
  if (await page.evaluate(() => window.__aruTwice)) return "reads everything that starts by itself twice at once";
  // Closed, it stops looking.
  await page.evaluate(() => window.__aruEmit("notch:hover", false));
  await page.clock.runFor(3000);
  await page.waitForTimeout(400);
  const before = await page.evaluate(() => (window.__aruCalls ?? {}).running_look);
  await page.clock.runFor(20_000);
  const after = await page.evaluate(() => (window.__aruCalls ?? {}).running_look);
  if (before == null || before !== after) return `looks while closed (${before} then ${after})`;
  return "";
}, "w=notch", undefined, SYSTEMS.windows);
await check("W09-whats-running-half", async (page) => {
  await page.evaluate(() => (window.__aruNoStarters = true));
  await openBoard(page, "What's running");
  return (await page.getByText("couldn't read what starts by itself").count()) ? "" : "doesn't say that half of it wasn't checked";
}, "w=notch", undefined, SYSTEMS.windows);

await check("W01-notifications-opt-in", async (page) => {
  await openBoard(page, "Notifications");
  if (!(await page.getByText("See messages from your other apps here").count())) return "Notifications should start off";
  await page.getByRole("button", { name: "Turn on", exact: true }).click();
  await page.waitForTimeout(200);
  if ((await page.locator(".notif").count()) !== 3) return "expected the three waiting notifications";
  await page.getByRole("button", { name: "Choose apps" }).click();
  await page.getByRole("button", { name: "Turn off app notifications" }).click();
  await page.waitForTimeout(200);
  return (await page.getByRole("button", { name: "Turn on", exact: true }).count()) ? "" : "it should turn off from the panel too";
}, "w=notch&fresh", undefined, SYSTEMS.windows);
await check("W01-notifications", async (page) => {
  const notif = (from, title, body) => ({ kind: "notif", title, body, art: null, from });
  const alert = (...list) => page.evaluate((x) => x.forEach((a) => window.__aruEmit("notch:alert", a)), list);
  const says = async (text) => (await page.locator(".peek-face", { hasText: text }).count()) > 0;
  await alert({ kind: "meeting", title: "Standup", body: "In 5 minutes", art: null }, notif("Chatter", "Maya", "Are we still on for eight?"));
  await page.waitForTimeout(300);
  if (!(await says("In 5 minutes"))) return "a notification covered the meeting alert";
  await page.waitForTimeout(6000);
  if (!(await says("still on for eight"))) return "the one that waited behind the meeting never showed";
  // Two apps at once: each gets its turn. More: one line for them all.
  await page.waitForTimeout(6200);
  await alert(notif("Chatter", "Maya", "One"), notif("Cloud Files", "Upload finished", "Two"));
  await page.waitForTimeout(300);
  if (!(await says("One"))) return "the first of two should show first";
  await page.waitForTimeout(3600);
  if (!(await says("Two"))) return "the second of two should follow";
  await page.waitForTimeout(6200);
  await page.evaluate(() => window.__aruEmit("notch:fullscreen", true));
  await alert(notif("Chatter", "Maya", "a"), notif("Chatter", "Maya", "b"), notif("Cloud Files", "x", "c"), notif("Post", "y", "d"));
  await page.waitForTimeout(300);
  if (await page.locator(".peek-face").count()) return "a notification dropped over a full-screen app";
  await page.evaluate(() => window.__aruEmit("notch:fullscreen", false));
  await page.waitForTimeout(300);
  if (!(await says("4 new notifications"))) return "leaving full screen should say what came in";
  await page.screenshot({ path: `${OUT}/notification-summary.png` });
  await page.waitForTimeout(6200);
  await alert({ ...notif("Chatter", "Maya", "Are we still on for eight? I can bring the projector if you book the room."), art: await page.evaluate(() => window.__TAURI_INTERNALS__.invoke("launcher_icon", { id: "Demo.Chat" })) });
  await page.waitForTimeout(500);
  await page.screenshot({ path: `${OUT}/notification-alert.png` });
  await page.evaluate(() => window.__aruEmit("notch:hover", true));
  await page.waitForTimeout(500);
  if ((await page.locator(".notif").count()) !== 3) return "hovering the alert should open the list";
  await page.screenshot({ path: `${OUT}/notifications.png` });
  await page.getByRole("button", { name: "Dismiss Maya" }).click();
  await page.waitForTimeout(200);
  if ((await page.locator(".notif").count()) !== 2) return "dismissing one should leave two";
  await page.getByRole("button", { name: "Choose apps" }).click();
  await page.getByRole("button", { name: "Chatter", exact: true }).click();
  if (!(await page.getByRole("button", { name: "Power & Battery", pressed: false }).count())) return "Windows' own notices should start hidden";
  await page.screenshot({ path: `${OUT}/notification-apps.png` });
  await page.getByRole("button", { name: "Done" }).click();
  await page.waitForTimeout(200);
  if ((await page.locator(".notif").count()) !== 1) return "an app switched off should leave the list";
  await page.getByRole("button", { name: "Hide app" }).click();
  await page.getByRole("button", { name: "Undo" }).click();
  await page.waitForTimeout(200);
  if ((await page.locator(".notif").count()) !== 1) return "Undo should bring the app back";
  // Opening one is reading it, as in Windows.
  await page.locator(".notif-open").click();
  await page.waitForTimeout(200);
  return (await page.locator(".notif").count()) === 0 ? "" : "an opened notification should leave the list";
}, "w=notch", undefined, SYSTEMS.windows);

// W02: a headset connecting, or another song, doesn't cover a meeting; and
// two devices low at once are both told, one after the other.
await check("W02-devices-wait-their-turn", async (page) => {
  const alert = (kind, title, body) => page.evaluate((x) => window.__aruEmit("notch:alert", x), { kind, title, body, art: null });
  const shown = async () => (await page.locator(".peek-body").allInnerTexts()).join();
  await alert("meeting", "Standup", "Starts in 5 min");
  await alert("media", "Golden Hour Drive", "Lumen Tide");
  await alert("device", "Desk Mouse", "Battery low: 12% left");
  await alert("device", "Desk Keyboard", "Battery low: 9% left");
  await page.waitForTimeout(400);
  if ((await shown()) !== "Starts in 5 min") return `the meeting alert was covered by "${await shown()}"`;
  await page.waitForTimeout(6000);
  if ((await shown()) !== "Battery low: 12% left") return `the mouse should be next, not "${await shown()}"`;
  await page.waitForTimeout(6100);
  if ((await shown()) !== "Battery low: 9% left") return `the keyboard should be last, not "${await shown()}"`;
  // Pushed aside before anyone could read it: it comes back. A low battery is only told once.
  await alert("timer", "Tea", "Time's up");
  await page.waitForTimeout(300);
  if ((await shown()) !== "Time's up") return `the timer should go first, not "${await shown()}"`;
  await page.waitForTimeout(6100);
  return (await shown()) === "Battery low: 9% left" ? "" : `the keyboard was cut off and never came back: "${await shown()}"`;
}, "w=notch");

// W03: headphones are announced as they connect, and today's battery level
// takes the place of last time's, on show or still waiting its turn.
await check("W03-device-level-corrects-itself", async (page) => {
  const alert = (kind, title, body, about) => page.evaluate((x) => window.__aruEmit("notch:alert", x), { kind, title, body, art: null, about });
  const shown = async () => (await page.locator(".peek-body").allInnerTexts()).join();
  await alert("device", "Studio Headphones", "Connected, 50% battery last time", "a");
  await page.waitForTimeout(400);
  if ((await shown()) !== "Connected, 50% battery last time") return `connecting should show at once, not "${await shown()}"`;
  await page.screenshot({ path: `${OUT}/device-last-time.png` });
  await alert("device", "Studio Headphones", "Connected, 40% battery", "a");
  await page.waitForTimeout(400);
  if ((await shown()) !== "Connected, 40% battery") return `the new level should replace the old, not "${await shown()}"`;
  await page.waitForTimeout(6000);
  if (await shown()) return "it should be told once, not twice";
  await alert("meeting", "Standup", "Starts in 5 min");
  await alert("device", "Studio Headphones", "Connected, 50% battery last time", "a");
  await alert("device", "Studio Headphones", "Connected, 40% battery", "a");
  await page.waitForTimeout(6400);
  if ((await shown()) !== "Connected, 40% battery") return `behind a meeting only the new level should wait, not "${await shown()}"`;
  await page.waitForTimeout(6100);
  return (await shown()) ? `nothing should be left, but "${await shown()}" is` : "";
}, "w=notch");

// C01: World clock. Ten countries to start, add one by typing its name,
// type a time to convert it, click a clock to convert from there.
await scenario("C01-world-clock", "w=notch", async (page) => {
  await openBoard(page, "Tools");
  await page.locator(".tool-tile", { hasText: "World clock" }).click();
  await page.waitForTimeout(200);
  const start = await page.locator(".wc-card").count();
  if (start < 9) return `expected the ten starting clocks, saw ${start}`;
  await page.getByLabel(/^Add a country or city/).fill("nepal");
  await page.keyboard.press("Enter");
  await page.waitForTimeout(200);
  if (!(await page.locator(".wc-card", { hasText: "Nepal" }).count())) return "typing a country should add its clock";
  const time = page.locator(".wc-time");
  await time.click();
  await page.waitForTimeout(100);
  await page.keyboard.type("9:00 pm");
  await page.keyboard.press("Enter");
  await page.waitForTimeout(200);
  if (!/9:00/.test(await time.inputValue())) return `typed time not kept: ${await time.inputValue()}`;
  const ny = (await page.locator(".wc-card", { hasText: "New York" }).locator(".wc-card-time").innerText()).trim();
  const want = await page.evaluate(() => {
    const d = new Date();
    d.setHours(21, 0, 0, 0);
    return d.toLocaleTimeString(undefined, { hour: "numeric", minute: "2-digit", timeZone: "America/New_York" });
  });
  if (ny !== want) return `New York should read ${want}, reads ${ny}`;
  await page.screenshot({ path: `${OUT}/world-clock.png` });
  await page.locator(".wc-card", { hasText: "Japan" }).locator(".wc-card-main").click();
  await page.waitForTimeout(200);
  return (await page.locator(".wc-from-name").innerText()).includes("Japan") ? "" : "clicking a clock should convert from there";
});

// L01: Translate hands text to the browser (Aru has no translator of its
// own): the command bar offers it and the tool opens with Indian languages first.
await scenario("L01-translate", "w=notch", async (page) => {
  await openBoard(page, "Tools");
  await page.locator(".tool-tile", { hasText: "Translate" }).click();
  await page.waitForTimeout(200);
  const to = page.getByRole("group", { name: "Translate to" });
  const first = await to.getByRole("button").first().innerText();
  if (first !== "Hindi") return `Indian languages should come first, saw ${first}`;
  const more = await to.locator("optgroup").first().getAttribute("label");
  if (more !== "Indian languages") return `Indian languages should lead the longer list too, saw ${more}`;
  await page.getByLabel("Text to translate").fill("good morning");
  await to.getByRole("combobox").selectOption({ label: "Punjabi" });
  await to.getByRole("button", { name: "Tamil" }).click();
  await page.getByRole("button", { name: "Translate to Tamil" }).click();
  await page.screenshot({ path: `${OUT}/translate.png` });
  return "";
});

// I01: Inbox. The keyboard keeps the open row in view, a short email gets a
// short frame, a change the mail server refuses is put back, and a list seen
// before is there at once.
const section = (page, name) => page.locator("nav.rail .rail-btn", { hasText: name }).first().click();
await scenario("I01-inbox", "", async (page) => {
  const rows = page.locator("button.mail-row");
  await rows.first().waitFor();
  const n = await rows.count();
  await page.setViewportSize({ width: 960, height: 620 });
  for (let i = 0; i < n; i++) await page.keyboard.press("j");
  await page.waitForTimeout(300);
  const at = await page.evaluate(() => {
    const r = document.querySelector(".mail-row.on").getBoundingClientRect();
    const l = document.querySelector(".mail-rows").getBoundingClientRect();
    return r.top >= l.top && r.bottom <= l.bottom + 1;
  });
  if (!at) return "J moved past the edge of the list";
  const tall = await page.locator("iframe.msg-body").evaluate((f) => f.clientHeight);
  if (tall > 300) return `a three-line email got a ${tall}px frame`;
  await page.evaluate(() => {
    const t = window.__TAURI_INTERNALS__;
    const real = t.invoke;
    t.invoke = (cmd, ...a) => (cmd === "mail_modify" ? Promise.reject("Could not archive") : real(cmd, ...a));
  });
  await page.keyboard.press("e");
  await page.locator(".mail-list [role=alert]").waitFor({ timeout: 2000 });
  if ((await rows.count()) !== n) return "an archive that failed lost the message";
  await page.keyboard.press("/");
  await page.keyboard.type("x");
  await page.keyboard.press("Escape");
  if (await page.getByLabel("Search mail", { exact: true }).inputValue()) return "Escape didn't clear the search";
  await section(page, "Money");
  await page.locator(".txn-day").first().waitFor();
  await page.evaluate(() => {
    window.__TAURI_INTERNALS__.invoke = () => new Promise(() => {});
  });
  await page.locator("nav.rail .rail-btn").first().click();
  await page.waitForTimeout(100);
  return (await rows.count()) === n ? "" : "going back to Inbox didn't show the last list at once";
});

// I02: the notch links to one message.
await scenario("I02-open-message", "", async (page) => {
  const row = page.locator("button.mail-row").nth(3);
  await row.waitFor();
  const subject = (await row.locator(".mail-subj").innerText()).trim();
  const m = await page.evaluate(async () => (await window.__TAURI_INTERNALS__.invoke("mail_list", { accounts: ["alex@example.com"], q: "", pages: {} })).messages);
  const target = m.find((x) => x.subject === subject) ?? m[0];
  for (let i = 0; i < 2; i++) {
    await section(page, "Money");
    await page.evaluate((r) => window.__aruEmit("navigate", r), `inbox:${target.account}#${target.id}`);
    await page.locator(".msg-subj", { hasText: target.subject }).waitFor({ timeout: 2000 });
  }
  return "";
});

// S01: Settings. The list down the side jumps to a group and follows the scroll.
await scenario("S01-settings-sections", "", async (page) => {
  await section(page, "Settings");
  const nav = page.getByRole("navigation", { name: "Settings sections" });
  await nav.getByText("Weather", { exact: true }).click();
  await page.waitForTimeout(800);
  if (!(await page.getByRole("heading", { name: "Weather" }).isVisible())) return "Weather isn't on screen after clicking it";
  await page.locator(".settings-body").evaluate((e) => e.scrollTo({ top: 0, behavior: "instant" }));
  await page.waitForTimeout(200);
  await page.locator(".settings-body").evaluate((e) => e.scrollTo({ top: 1, behavior: "instant" }));
  await page.waitForTimeout(200);
  return (await nav.locator("[aria-current]").innerText()) === "Email accounts" ? "" : "the list doesn't follow the scroll";
});

// The shortcut that hides the notch: off at first, a taken one is refused and
// changes nothing, and what arrived meanwhile waits in the main window.
await scenario("hide-shortcut", "", async (page) => {
  await section(page, "Settings");
  const keys = page.getByRole("group", { name: "Show or hide the notch" });
  const picked = () => page.evaluate(() => window.__TAURI_INTERNALS__.invoke("settings_all").then((s) => s["notch.hide_key"] ?? "off"));
  if ((await picked()) !== "off") return "it should start off";
  await page.evaluate(() => { window.__aruTakenKey = "ctrl+alt+n"; });
  await keys.locator("button").nth(1).click();
  await page.getByRole("alert").getByText("already taken").waitFor({ timeout: 2000 });
  if ((await picked()) !== "off") return "a taken shortcut was saved";
  await keys.locator("button").nth(2).click();
  await page.waitForTimeout(200);
  if ((await picked()) !== "ctrl+shift+h") return "a free shortcut wasn't saved";
  if (await page.getByText("already taken").count()) return "still says taken";
  await page.evaluate(() => { window.__aruWaiting = [{ kind: "agent-ask", title: "Claude asks", body: "Bash: ls" }]; window.__aruEmit("alerts:waiting", null); });
  await page.getByRole("button", { name: "Alerts (1)" }).click();
  await page.getByText("Bash: ls").waitFor({ timeout: 2000 });
  await page.getByRole("button", { name: "Clear alerts" }).click();
  await page.waitForTimeout(200);
  return (await page.getByRole("button", { name: /^Alerts \(/ }).count()) ? "the alerts stay after clearing" : "";
});

// Something wrong? Tell us: opens the browser with the words in, sends nothing
// itself, and closing the box by accident keeps what was typed.
await scenario("S03-tell-us", "", async (page) => {
  await section(page, "Settings");
  await page.evaluate(() => {
    const t = window.__TAURI_INTERNALS__;
    const real = t.invoke;
    window.__opened = [];
    t.invoke = (cmd, args) => (cmd.startsWith("plugin:opener|") ? (window.__opened.push(args.url), Promise.resolve()) : real(cmd, args));
  });
  const words = "The notch froze & 50% was gone";
  const box = page.getByRole("dialog", { name: "Something wrong? Tell us" });
  await page.getByRole("button", { name: "Tell us", exact: true }).click();
  const send = box.getByRole("button", { name: "Continue in browser" });
  if (!(await send.isDisabled())) return "an empty message can be sent";
  await page.keyboard.type(words);
  await page.keyboard.press("Escape");
  if (await box.count()) return "Escape doesn't close it";
  await page.getByRole("button", { name: "Tell us", exact: true }).click();
  if ((await box.getByRole("textbox").inputValue()) !== words) return "closing it lost what was typed";
  if ((await page.evaluate(() => window.__opened.length)) !== 0) return "something opened before it was asked to";
  await send.click();
  await box.getByRole("status").getByText("Press Submit").waitFor({ timeout: 2000 });
  await box.getByRole("button", { name: "Use GitHub instead" }).click();
  await box.getByRole("status").getByText("Press Create").waitFor({ timeout: 2000 });
  const [form, github] = (await page.evaluate(() => window.__opened)).map((u) => new URL(u));
  if (![...form.searchParams.values()].some((v) => v.startsWith(`${words}\n\n(Aru `))) return `the form opened as ${form}`;
  return github.searchParams.get("what") === words && github.searchParams.get("version") ? "" : `GitHub opened as ${github}`;
});

// Enter in the search only jumps: it must not press what it lands on.
await scenario("S02-settings-search-enter", "", async (page) => {
  await section(page, "Settings");
  const box = page.getByLabel("Search settings");
  await box.fill("colour wave");
  const wave = page.getByRole("switch", { name: "Colour wave" });
  const was = await wave.getAttribute("aria-checked");
  await box.press("Enter");
  await page.waitForTimeout(200);
  if (!(await wave.evaluate((e) => e === document.activeElement))) return "Enter doesn't go to the setting";
  return (await wave.getAttribute("aria-checked")) === was ? "" : "Enter in the search flipped the switch it found";
});

await scenario("vault-images-stay", "fixture=vault-elsewhere", async (page) => {
  await page.locator("nav.rail .rail-btn", { hasText: "Vault" }).first().click();
  // Written with http:, asked for over https: nothing answers any other address.
  await page.route("https://pictures.example/a.svg", (route) => route.fulfill({ contentType: "image/svg+xml", body: '<svg xmlns="http://www.w3.org/2000/svg" width="9" height="9"/>' }));
  await page.evaluate(() => void (window.__aruDisk = "![x](http://pictures.example/a.svg)"));
  await page.locator(".tree-row", { hasText: "Projects" }).click();
  await page.locator(".tree-row", { hasText: "Launch plan" }).click();
  const show = page.getByRole("button", { name: "Show images" });
  await show.click();
  await page.locator(".editor .seg button", { hasText: "Edit" }).click();
  await page.locator(".editor .seg button", { hasText: "Read" }).click();
  await page.locator(".md-read img").waitFor();
  return (await show.count()) ? "the pictures are hidden again after editing" : "";
});

await scenario("Y03-dot-made-yours", "", async (page) => {
  await section(page, "Settings");
  await page.getByRole("navigation", { name: "Settings sections" }).getByText("Dot", { exact: true }).click();
  const look = () => page.evaluate(() => document.querySelector(".dot-preview canvas").toDataURL());
  const settle = async () => {
    for (let i = 0; i < 45; i++) await page.clock.runFor(100);
  };
  await settle();
  const cat = await look();
  await page.getByRole("button", { name: "Crab", exact: true }).click();
  await settle();
  const crab = await look();
  if (crab === cat) return "the crab looks like the cat";
  await page.getByRole("textbox", { name: "Name", exact: true }).fill("Mochi");
  await settle();
  if (!/^Mochi/.test(await page.locator(".dot-preview canvas").getAttribute("aria-label"))) return "the name didn't stick";
  await page.getByRole("button", { name: "Rainbow" }).click();
  await settle();
  await page.locator("#set-dot").screenshot({ path: `${OUT}/dot-settings.png` });
  await page.getByRole("button", { name: "Draw your own" }).click();
  const light = page.getByRole("button", { name: "Row 7, light 5" });
  const before = await light.getAttribute("aria-pressed");
  await light.scrollIntoViewIfNeeded();
  const box = await light.boundingBox();
  await page.mouse.move(box.x + 11, box.y + 11);
  await page.mouse.down();
  await page.mouse.move(box.x + 11, box.y - 11, { steps: 3 });
  await page.mouse.up();
  await page.waitForTimeout(200);
  if ((await light.getAttribute("aria-pressed")) === before) return "a light didn't change when painted";
  await settle();
  await page.locator("#set-dot").screenshot({ path: `${OUT}/dot-drawing.png` });
  // A screen reader clicks without a pointer; the right button draws nothing.
  const lit = await light.getAttribute("aria-pressed");
  await light.click({ button: "right" });
  if ((await light.getAttribute("aria-pressed")) !== lit) return "a right-click draws";
  await light.evaluate((e) => e.click());
  await page.waitForTimeout(100);
  if ((await light.getAttribute("aria-pressed")) === lit) return "a click without a pointer doesn't draw";
  await light.click();
  await page.waitForTimeout(100);
  if ((await light.getAttribute("aria-pressed")) !== lit) return "a click with the mouse counts twice or not at all";
  // The picked colour shows when the keyboard is on it.
  const ring = (e) => getComputedStyle(e).outlineColor;
  const picked = page.locator('#set-dot .msgp-colors [aria-pressed="true"]');
  const plain = await picked.evaluate(ring);
  await picked.focus();
  await page.keyboard.press("Tab");
  await page.keyboard.press("Shift+Tab");
  if ((await picked.evaluate(ring)) === plain) return "the picked colour doesn't show the keyboard is on it";
  await page.getByRole("button", { name: "Reset", exact: true }).click();
  await settle();
  if ((await look()) !== cat) return "Reset doesn't bring the cat back";
});

// On a busy computer a save, and the news of it, come late. Neither may undo
// what was typed or picked since. The news can also come after the save is done.
for (const late of ["save", "news"]) await scenario(`Y04-dot-slow-${late}`, "", async (page) => {
  await page.evaluate((late) => {
    const t = window.__TAURI_INTERNALS__;
    const invoke = t.invoke;
    t.invoke = async (c, a, o) => {
      const wait = c === "settings_set" ? new Promise((r) => setTimeout(r, 150)).then(() => invoke(c, a, o)) : null;
      return late === "news" && wait ? null : (wait ?? invoke(c, a, o));
    };
  }, late);
  await section(page, "Settings");
  const dot = page.locator("#set-dot");
  const name = dot.getByRole("textbox", { name: "Name", exact: true });
  await name.click();
  for (const letter of "Mochi") {
    await page.keyboard.type(letter);
    await page.clock.runFor(80);
  }
  await dot.getByRole("button", { name: "Crab", exact: true }).click();
  await page.clock.runFor(80);
  await dot.getByRole("button", { name: "Rainbow" }).click();
  await page.clock.runFor(1000);
  if ((await name.inputValue()) !== "Mochi") return `typed Mochi, got ${await name.inputValue()}`;
  const saved = await page.evaluate(async () => JSON.parse((await window.__TAURI_INTERNALS__.invoke("settings_all")).dot));
  return saved.name === "Mochi" && saved.pet === "crab" && saved.color === "rainbow" ? "" : `saved ${JSON.stringify(saved)}`;
});

// Readings picked before Dot existed don't have it: its own section says so and turns it on.
await scenario("Y05-dot-switch", "", async (page) => {
  await page.evaluate(() => window.__TAURI_INTERNALS__.invoke("settings_set", { key: "ticker.items", value: '["time","cpu"]' }));
  await section(page, "Settings");
  const on = page.locator("#set-dot").getByRole("switch", { name: "Show in the notch" });
  if ((await on.getAttribute("aria-checked")) !== "false") return "it says Dot is on when it isn't";
  await on.click();
  await page.waitForTimeout(100);
  await page.locator("#set-dot").screenshot({ path: `${OUT}/dot-switch.png` });
  const cat = page.locator("#set-dot").getByRole("switch", { name: "Show in the terminal" });
  if ((await cat.getAttribute("aria-checked")) !== "false") return "the terminal cat isn't off by itself";
  await cat.click();
  await page.getByText("every Claude Code session you start from now on").waitFor({ timeout: 3000 });
  await page.locator("#set-dot").screenshot({ path: `${OUT}/dot-terminal.png` });
  if (!(await page.evaluate(() => window.__TAURI_INTERNALS__.invoke("terminal_cat")))) return "the terminal cat isn't on after its switch";
  const items = await page.evaluate(async () => (await window.__TAURI_INTERNALS__.invoke("settings_all"))["ticker.items"]);
  return items === '["time","cpu","dot"]' ? "" : `the readings became ${items}`;
});

// S03: each font and icon style from Settings > Look shows on the notch, cuts
// off no text the usual look shows, and goes back.
await scenario("S03-look", "w=notch", async (page) => {
  const pick = (font, icons) =>
    page.evaluate(
      async (saved) => {
        for (const [key, value] of saved) await window.__TAURI_INTERNALS__.invoke("settings_set", { key, value });
      },
      [["look.font", font], ["look.icons", icons]],
    );
  // The icon of the Mail button, and every text that doesn't fit its box.
  const seen = async () => {
    await page.waitForTimeout(400);
    return page.evaluate(async () => {
      await document.fonts.ready;
      const cut = [...document.querySelectorAll(".shell *")].filter((e) => !e.closest("svg, canvas") && e.clientWidth > 0 && getComputedStyle(e).display !== "inline" && (e.scrollWidth > e.clientWidth + 1 || e.scrollHeight > e.clientHeight + 2));
      return {
        icon: document.querySelector(".apps-btn svg").innerHTML,
        font: getComputedStyle(document.querySelector(".apps-btn")).fontFamily.split(",")[0],
        loaded: [...document.fonts].filter((f) => f.status === "loaded").map((f) => f.family.replace(/"/g, "")),
        cut: cut.map((e) => `${e.className}: ${e.textContent.slice(0, 40)}`),
      };
    });
  };
  await page.evaluate(() => window.__aruEmit("notch:hover", true));
  await page.waitForTimeout(500);
  await page.locator("button.apps-btn").click();
  const own = await seen();
  const icons = new Set([own.icon]);
  for (const [font, name, style] of [["geist", "Aru Geist", "thin"], ["figtree", "Aru Figtree", "bold"], ["atkinson", "Aru Atkinson", "solid"]]) {
    await pick(font, style);
    const now = await seen();
    icons.add(now.icon);
    if (!now.font.includes(name) || !now.loaded.includes(name)) return `${font} isn't shown (${now.font})`;
    const cut = now.cut.filter((c) => !own.cut.includes(c));
    if (cut.length) return `${font} cuts off: ${cut.join(" | ")}`;
    await page.screenshot({ path: `${OUT}/look-${font}-${style}.png` });
  }
  if (icons.size !== 4) return "the icon styles look the same";
  await pick("no-such-font", "no-such-style");
  const back = await seen();
  return back.icon === own.icon && back.font === own.font ? "" : "an unknown look doesn't fall back to Aru's own";
});

// S04: Star and Share, on the board and in the main window. They open the right
// pages with the words filled in, and Escape closes only the little list.
for (const [name, query] of [["S04-share-notch", "w=notch"], ["S04-share-window", ""]]) {
  await scenario(name, query, async (page) => {
    await page.evaluate(() => {
      window.__opened = [];
      const t = window.__TAURI_INTERNALS__, was = t.invoke;
      t.invoke = (cmd, args, o) => {
        if (cmd === "plugin:opener|open_url") window.__opened.push(String(args.url));
        if (cmd === "clip_copy") return (window.__copied = args.text), Promise.resolve();
        return was(cmd, args, o);
      };
      window.__aruEmit("notch:hover", true);
    });
    const share = page.getByRole("button", { name: "Share Aru", exact: true });
    const list = page.getByRole("group", { name: "Share Aru on" });
    await page.getByRole("button", { name: "Star Aru on GitHub" }).click();
    await share.click();
    await list.waitFor();
    await page.screenshot({ path: `${OUT}/${name}-open.png` });
    await page.keyboard.press("Escape");
    if (await list.count()) return "Escape left the list open";
    if (!(await share.isVisible())) return "Escape closed more than the list";
    for (const to of ["X (Twitter)", "LinkedIn"]) {
      await share.click();
      await list.getByRole("button", { name: to }).click();
    }
    await page.getByText("Copied too").waitFor();
    await page.screenshot({ path: `${OUT}/${name}-note.png` });
    const [star, x, linkedin] = await page.evaluate(() => window.__opened);
    const copied = await page.evaluate(() => window.__copied);
    if (star !== "https://github.com/aryamthecodebreaker/aru") return `Star opened ${star}`;
    if (!x?.startsWith("https://x.com/intent/post?") || !linkedin?.startsWith("https://www.linkedin.com/feed/?")) return `Share opened ${x} and ${linkedin}`;
    if (!copied?.startsWith("Hi! Aru is") || new URL(x).searchParams.get("text") !== copied) return `the words differ: ${copied}`;
    return "";
  });
}

// S02: Resize, at the top of Settings, changes the notch's size and puts it back.
await scenario("S02-resize", "", async (page) => {
  const saved = () => page.evaluate(() => window.__TAURI_INTERNALS__.invoke("settings_all").then((s) => s["notch.scale"]));
  await section(page, "Settings");
  await page.getByRole("button", { name: "Resize", exact: true }).click();
  const bar = page.getByRole("region", { name: "Resize the notch" });
  await bar.getByRole("button", { name: "Bigger notch" }).click();
  await bar.getByRole("button", { name: "Bigger notch" }).click();
  if ((await saved()) !== "1.1") return `two steps bigger saved ${await saved()}`;
  await page.screenshot({ path: `${OUT}/settings-resize.png` });
  await bar.getByLabel("Notch size", { exact: true }).fill("80");
  if ((await saved()) !== "0.8") return `the slider saved ${await saved()}`;
  if (!(await bar.getByRole("button", { name: "Smaller notch" }).isDisabled())) return "it offers to go below the smallest size";
  await bar.getByRole("button", { name: "Reset the notch to 100%" }).click();
  if ((await saved()) !== "1") return `Reset saved ${await saved()}`;
  await page.getByRole("button", { name: "Resize", exact: true }).click();
  return (await bar.count()) ? "Resize didn't close it" : "";
});

// E01: an event being typed survives a stray click outside it.
await scenario("E01-event-draft", "", async (page) => {
  await section(page, "Calendar");
  await page.getByRole("button", { name: "New event" }).click();
  await page.getByLabel("Title", { exact: true }).fill("Dentist");
  await page.mouse.click(10, 700);
  if ((await page.getByLabel("Title", { exact: true }).inputValue()) !== "Dentist") return "clicking outside lost the event";
  await page.getByRole("button", { name: "Cancel" }).click();
  return (await page.getByRole("dialog").count()) ? "Cancel didn't close it" : "";
});

// E02 (issue #100): a birthday is saved as repeating every year.
await scenario("E02-yearly-event", "", async (page) => {
  await section(page, "Calendar");
  await page.getByRole("button", { name: "New event" }).click();
  await page.getByLabel("Title", { exact: true }).fill("Sam's birthday");
  await page.getByRole("switch", { name: "All day" }).click();
  // Back to the year of birth: still one day long.
  for (const typed of ["31998-12-27", "0001-12-27", "1998-12-27"]) await page.getByLabel("First day").fill(typed);
  if ((await page.getByLabel("Last day").inputValue()) !== "1998-12-27") return "moving the first day left the last day behind";
  await page.getByLabel("Repeat", { exact: true }).selectOption({ label: "Every year" });
  await page.screenshot({ path: `${OUT}/event-yearly.png` });
  await page.getByRole("dialog").getByRole("button", { name: /^(Save|Add)/ }).click();
  await page.getByRole("dialog").waitFor({ state: "detached" });
  const saved = await page.evaluate(() => window.__TAURI_INTERNALS__.invoke("my_event_get", { id: 1 }));
  return saved?.repeat === "yearly" ? "" : `saved to repeat "${saved?.repeat}"`;
});

// E04 (issue #728): an app password copied before this account's turn stays
// where it is; one copied now is filled in and connects by itself.
await scenario("E04-old-app-password", "", async (page) => {
  await page.evaluate(() => (window.__aruClipboard = "oldp assw ordo fice"));
  await section(page, "Settings");
  await page.getByRole("button", { name: "Other email" }).click();
  const email = page.getByRole("textbox", { name: /email/i }).first();
  await email.fill("sam@fastmail.example");
  const pw = page.getByLabel("App password");
  await pw.waitFor();
  await page.waitForTimeout(2600);
  if (await page.evaluate(() => window.__aruAdded)) return "signed in with a password copied for another account";
  if (await pw.inputValue()) return "filled in a password copied for another account";
  await page.evaluate(() => (window.__aruClipboard = "fres hpas swor dnow"));
  await page.waitForFunction(() => window.__aruAdded);
  const got = await page.evaluate(() => `${window.__aruAdded.email} ${window.__aruAdded.password}`);
  return got === "sam@fastmail.example fres hpas swor dnow" ? "" : `connected with ${got}`;
});

// E03 (issue #101): My events saved as a file, and nothing to save said plainly.
await scenario("E03-export-events", "", async (page) => {
  await section(page, "Calendar");
  const save = page.getByRole("button", { name: "Export .ics" });
  await save.click();
  await page.getByRole("alert").filter({ hasText: "You haven't added any events" }).waitFor();
  await page.evaluate(() => window.__TAURI_INTERNALS__.invoke("my_event_save", { event: { id: 0, title: "Dentist", start: 1796288400, end: 1796292000, all_day: false, link: "", location: "", notes: "", color: "", repeat: "" } }));
  await save.click();
  await page.getByText(/My events are saved in Downloads, as Aru events .*\.ics/).waitFor();
  await page.screenshot({ path: `${OUT}/event-export.png` });
  await page.getByRole("status").getByRole("button", { name: "Close" }).click();
  return (await page.getByText("My events are saved").count()) ? "Close left the notice there" : "";
});

// E05 (issue #741): the calendar's windows take the keyboard, keep it and give it back.
await scenario("calendar-full-storage", "", async (page) => {
  await section(page, "Calendar");
  await page.getByRole("button", { name: "New event" }).click();
  await page.getByLabel("Title", { exact: true }).fill("Practice");
  await page.evaluate(() => {
    const write = Storage.prototype.setItem;
    Storage.prototype.setItem = function (key, value) {
      if (key === "aru.eventSaveTo") throw new DOMException("Full", "QuotaExceededError");
      write.call(this, key, value);
    };
  });
  await page.getByRole("button", { name: "Save", exact: true }).click();
  await page.getByRole("dialog").waitFor({ state: "detached", timeout: 3000 });
  return "";
});

await scenario("E05-calendar-keyboard", "", async (page) => {
  await section(page, "Calendar");
  const inside = () => page.evaluate(() => !!document.activeElement?.closest("[role=dialog]"));
  const name = () => page.evaluate(() => document.activeElement?.textContent?.trim() || document.activeElement?.tagName);
  const chip = page.locator(".week button").filter({ hasText: /\w/ }).first();
  await chip.focus();
  const from = await name();
  await page.keyboard.press("Enter");
  await page.getByRole("dialog").waitFor();
  for (const key of ["Tab", "Shift+Tab"]) {
    for (let i = 0; i < 12; i++) {
      await page.keyboard.press(key);
      if (!(await inside())) return `${key} ${i + 1} left the event's window for "${await name()}"`;
    }
  }
  await page.keyboard.press("Escape");
  await page.getByRole("dialog").waitFor({ state: "detached" });
  if ((await name()) !== from) return `closing went to "${await name()}", not back to "${from}"`;
  await page.getByRole("button", { name: "New event" }).focus();
  await page.keyboard.press("Enter");
  await page.getByRole("dialog").waitFor();
  for (let i = 0; i < 30; i++) {
    await page.keyboard.press("Tab");
    if (!(await inside())) return `Tab ${i + 1} left New event for "${await name()}"`;
  }
  await page.getByRole("dialog").getByRole("button", { name: "Close" }).or(page.getByRole("dialog").getByRole("button", { name: "Cancel" })).first().click();
  await page.getByRole("dialog").waitFor({ state: "detached" });
  return /New event/.test(await name()) ? "" : `closing New event went to "${await name()}"`;
});

// S20 (issues #738, #739): one truth for clipboard history, whichever switch
// turned it off, and a new town shows without opening Settings again.
await scenario("S20-switches-agree", "", async (page) => {
  await page.evaluate(() => window.__TAURI_INTERNALS__.invoke("settings_set", { key: "features.off", value: JSON.stringify(["track.clipboard"]) }));
  await section(page, "Settings");
  const history = page.getByRole("group", { name: "Clipboard history" });
  const picked = () => history.locator("[aria-pressed=true]").innerText();
  await history.waitFor();
  if ((await picked()) !== "Off") return `switched off under Features, but Privacy says ${await picked()}`;
  await page.getByText("Waits until Clipboard history is on").waitFor();
  await history.getByText("On", { exact: true }).click();
  await page.waitForTimeout(200);
  if ((await picked()) !== "On") return "On in Privacy didn't turn it on";
  const saved = await page.evaluate(() => window.__TAURI_INTERNALS__.invoke("settings_all"));
  if (/track\.clipboard/.test(saved["features.off"] ?? "")) return "On left the Features switch off";
  if (await page.getByText("Waits until Clipboard history is on").count()) return "Clean copied links still says it waits";
  await page.evaluate(() => window.__TAURI_INTERNALS__.invoke("weather_set_place", { place: { name: "Reykjavik", lat: 64.1, lon: -21.9 } }));
  await page.locator("#set-weather").getByText("Reykjavik").first().waitFor({ timeout: 3000 });
  return "";
});

// B01: the command bar. Something to pick before typing, and no wild guesses
// once something really matches.
await scenario("B01-command-bar", "w=notch", async (page) => {
  await page.evaluate(() => window.__aruEmit("notch:command", true));
  const rows = page.locator(".cmd-row");
  await rows.first().waitFor();
  if ((await rows.count()) < 6) return "the empty command bar offers too little";
  await page.getByLabel("Command bar").fill("calendar");
  await page.waitForTimeout(200);
  const titles = await page.locator(".cmd-title").allInnerTexts();
  if (!titles.every((t) => /calendar|event/i.test(t))) return `loose matches for "calendar": ${titles.join(" / ")}`;
  await page.getByLabel("Command bar").fill("note pasta 8 min");
  await page.waitForTimeout(200);
  const first = await page.locator(".cmd-title").first().innerText();
  return first === "Save note: pasta 8 min" ? "" : `"note pasta 8 min" offers "${first}" first`;
});

// B02: sums. An answer to copy, or why there is none, and then Enter must
// still search the web, never copy.
await scenario("B02-calculator", "w=notch", async (page) => {
  await page.evaluate(() => window.__aruEmit("notch:command", true));
  const box = page.getByLabel("Command bar");
  const first = page.locator(".cmd-row.on .cmd-title");
  const said = page.locator(".cmd-problem");
  for (const [q, answer] of [["2(3+4)", "= 14"], ["100 choose 2", "= 4,950"], ["sin(30 deg)", "= 0.5"], ["asin(1) in degrees", "= 90°"]]) {
    await box.fill(q);
    await page.waitForTimeout(100);
    const got = await first.innerText();
    if (!got.startsWith(answer)) return `${q} shows "${got}"`;
    if (await said.count()) return `${q} has an answer and a problem`;
  }
  for (const q of ["1/0", "sqrt(-1)"]) {
    await box.fill(q);
    await page.waitForTimeout(100);
    if (!(await said.count())) return `${q} doesn't say why it has no answer`;
    if (!/^Search/.test(await first.innerText())) return `Enter on ${q} no longer searches`;
  }
  return "";
});

// P01: memory. Open the board, visit every panel, close it, many times
// over; after garbage collection the page must settle back, not keep
// growing (docs/TESTING.md, "Memory"). Also holds the settled JS heap of
// each window to a budget, so a heavy dependency or cache shows up here.
const HEAP_BUDGET_MB = { notch: 24, main: 28 };
async function heap(page) {
  const cdp = await page.context().newCDPSession(page);
  await cdp.send("HeapProfiler.collectGarbage");
  await cdp.send("HeapProfiler.collectGarbage");
  await cdp.send("Performance.enable");
  const { metrics } = await cdp.send("Performance.getMetrics");
  const m = Object.fromEntries(metrics.map((x) => [x.name, x.value]));
  await cdp.detach();
  return { mb: m.JSHeapUsedSize / 1048576, nodes: m.Nodes, listeners: m.JSEventListeners };
}
const fmt = (h) => `${h.mb.toFixed(1)} MB heap, ${h.nodes} nodes, ${h.listeners} listeners`;
await scenario("P01-board-memory", "w=notch", async (page) => {
  const titles = await (async () => {
    await page.evaluate(() => window.__aruEmit("notch:hover", true));
    await page.waitForTimeout(400);
    await page.locator("button.apps-btn").click();
    const t = await page.locator(".apps-grid .app-tile span").allInnerTexts();
    await page.evaluate(() => window.__aruEmit("notch:hover", false));
    return t;
  })();
  const cycle = async () => {
    for (const t of titles) {
      await page.evaluate(() => window.__aruEmit("notch:hover", true));
      await page.waitForTimeout(60);
      await page.locator("button.apps-btn").click();
      await page.locator(".apps-grid .app-tile", { hasText: t }).first().click();
      await page.waitForTimeout(80);
      await page.evaluate(() => window.__aruEmit("notch:hover", false));
      await page.waitForTimeout(60);
    }
  };
  await cycle();
  await cycle();
  await page.waitForTimeout(1500);
  const warm = await heap(page);
  for (let i = 0; i < 4; i++) await cycle();
  await page.waitForTimeout(1500);
  const after = await heap(page);
  console.log(`      notch warm: ${fmt(warm)}; after ${4 * titles.length} more open/close: ${fmt(after)}`);
  if (warm.mb > HEAP_BUDGET_MB.notch) return `notch heap ${warm.mb.toFixed(1)} MB is over its ${HEAP_BUDGET_MB.notch} MB budget`;
  if (after.mb - warm.mb > 2) return `heap grew ${(after.mb - warm.mb).toFixed(1)} MB over repeated open/close`;
  if (after.nodes > warm.nodes * 1.15 + 50) return `DOM nodes grew from ${warm.nodes} to ${after.nodes}`;
  if (after.listeners > warm.listeners * 1.15 + 20) return `listeners grew from ${warm.listeners} to ${after.listeners}`;
  return "";
});
await scenario("P01-main-memory", "", async (page) => {
  const names = await page.locator("nav.rail .rail-btn .grow").allInnerTexts();
  const cycle = async () => {
    for (const n of names) {
      await page.locator("nav.rail .rail-btn", { hasText: n }).first().click();
      await page.waitForTimeout(120);
    }
  };
  await cycle();
  await page.waitForTimeout(1500);
  const warm = await heap(page);
  for (let i = 0; i < 5; i++) await cycle();
  await page.waitForTimeout(1500);
  const after = await heap(page);
  console.log(`      main warm: ${fmt(warm)}; after 5 more passes: ${fmt(after)}`);
  if (warm.mb > HEAP_BUDGET_MB.main) return `main heap ${warm.mb.toFixed(1)} MB is over its ${HEAP_BUDGET_MB.main} MB budget`;
  if (after.mb - warm.mb > 2) return `heap grew ${(after.mb - warm.mb).toFixed(1)} MB over repeated section switches`;
  if (after.nodes > warm.nodes * 1.15 + 50) return `DOM nodes grew from ${warm.nodes} to ${after.nodes}`;
  return "";
});

await browser.close();
writeFileSync(`${OUT}/results${PARTS > 1 ? `-${PART}` : ""}.json`, JSON.stringify({ clock: CLOCK.toISOString(), results }, null, 2));
const failed = results.filter((r) => r.ok === false);
const gaps = results.filter((r) => r.ok === "gap");
if (gaps.length) console.log(`${gaps.length} known gap(s), reported but not failing`);
console.log(`\n${results.filter((r) => r.ok === true).length}/${results.length} passed`);
// Nothing ran means nothing was proved (a shared run counts all its parts).
if (!results.length && PARTS === 1) console.log(`no check matches "${ONLY}"`);
process.exit(failed.length || (!results.length && PARTS === 1) ? 1 : 0);
