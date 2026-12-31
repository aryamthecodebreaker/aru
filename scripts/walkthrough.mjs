// Walks through the real app on Windows as a new user would: first start, the
// tour, every notch panel, every tool and every main-window section. Reports
// errors shown on screen, text that is cut off and anything wider than its
// box, and how long each panel takes to draw.
//
//   node scripts/walkthrough.mjs <path to aru.exe> [--out walkthrough]
//
// Like open_main_smoke.mjs it talks to the pages over WebView2's debugging
// port, asked for by policy (HKLM), so it needs an administrator. The mouse
// and the screen pictures come from scripts/desktop_win.py (needs Pillow).
import { execFileSync, spawn } from "node:child_process";
import { existsSync, mkdirSync, readFileSync, writeFileSync } from "node:fs";
import { createRequire } from "node:module";
import { homedir } from "node:os";
import { fileURLToPath } from "node:url";

const { chromium } = await import("playwright-core").catch(() => createRequire(import.meta.url)("playwright-core"));

const exe = process.argv[2];
const outAt = process.argv.indexOf("--out");
const OUT = outAt > 0 ? process.argv[outAt + 1] : "walkthrough";
const PORT = 9333;
const POLICY = "HKLM\\SOFTWARE\\Policies\\Microsoft\\Edge\\WebView2\\AdditionalBrowserArguments";
const HELPER = fileURLToPath(new URL("./desktop_win.py", import.meta.url));
mkdirSync(OUT, { recursive: true });

const sleep = (ms) => new Promise((r) => setTimeout(r, ms));
const desktop = (...args) => execFileSync("python", [HELPER, ...args.map(String)], { encoding: "utf8" }).trim();
const slug = (s) => s.toLowerCase().replace(/[^a-z0-9]+/g, "-");

const problems = [];
const problem = (where, what) => {
  problems.push({ where, what });
  console.log(`PROBLEM  ${where}: ${what}`);
};

async function until(ms, what, fn) {
  const end = Date.now() + ms;
  while (Date.now() < end) {
    const v = await Promise.resolve(fn()).catch(() => null);
    if (v) return v;
    await sleep(250);
  }
  throw new Error(`${what}: not within ${ms / 1000} s`);
}

/** Errors on show, cut-off text and boxes wider than their parent. */
const look = (page, root) =>
  page.evaluate((sel) => {
    const box = document.querySelector(sel);
    if (!box) return [`nothing drawn (${sel})`];
    const found = [];
    const name = (e) => `${e.tagName.toLowerCase()}${[...e.classList].map((c) => `.${c}`).join("")}`;
    const says = (e) => (e.textContent ?? "").trim().replace(/\s+/g, " ").slice(0, 90);
    for (const e of box.querySelectorAll(".notice:not(.info), .error, [role=alert]")) if (says(e)) found.push(`shows "${says(e)}"`);
    if (box.scrollWidth > box.clientWidth + 1) found.push(`${name(box)} is wider than its box`);
    for (const e of box.querySelectorAll("*")) {
      if (!e.childElementCount && e.scrollWidth > e.clientWidth + 1 && e.clientWidth > 0 && getComputedStyle(e).overflowX !== "visible" && says(e)) {
        found.push(`cut off: ${name(e)} "${says(e)}"${e.title || e.closest("[title]") ? "" : " (no tooltip)"}`);
      }
    }
    return [...new Set(found)];
  }, root);

async function picture(page, name, sel) {
  const clip = sel && (await page.locator(sel).first().boundingBox());
  await page.screenshot({ path: `${OUT}/${name}.jpg`, type: "jpeg", quality: 72, ...(clip && { clip }) }).catch((e) => problem(name, `no picture (${e.message.split("\n")[0]})`));
}

async function step(name, page, sel, run) {
  try {
    await run?.();
    for (const f of await look(page, sel)) problem(name, f);
  } catch (e) {
    problem(name, e.message.split("\n")[0]);
  }
  await picture(page, name, sel);
}

/** Milliseconds from a click until the page stops changing (at most 6 s). */
const settle = (page, sel) =>
  page.evaluate(
    (s) =>
      new Promise((done) => {
        const start = performance.now();
        let last = start;
        // The LED canvases and clocks never stop, so watch elements being
        // added or removed, not every change.
        const o = new MutationObserver(() => (last = performance.now()));
        o.observe(document.querySelector(s) ?? document.body, { childList: true, subtree: true });
        const t = setInterval(() => {
          const now = performance.now();
          if (now - last < 700 && now - start < 6000) return;
          clearInterval(t);
          o.disconnect();
          done(Math.round(last - start));
        }, 50);
      }),
    sel,
  );

// Claude Code has been run here before, as on the computer of anyone who uses it.
mkdirSync(`${homedir()}/.claude`, { recursive: true });
// So has Kilo, which stands for the other coding agents.
const kilo = `${homedir()}/.config/kilo`;
mkdirSync(kilo, { recursive: true });
execFileSync("reg", ["add", POLICY, "/v", "aru.exe", "/t", "REG_SZ", "/d", `--remote-debugging-port=${PORT}`, "/f"], { stdio: "ignore" });
const app = spawn(exe, [], { stdio: "ignore" });
let browser;
try {
  browser = await until(60_000, "remote debugging", () => chromium.connectOverCDP(`http://127.0.0.1:${PORT}`));
  const pages = () => browser.contexts().flatMap((c) => c.pages());
  const notch = await until(30_000, "notch page", () => pages().find((p) => p.url().includes("w=notch")));
  const main = await until(30_000, "main page", () => pages().find((p) => !p.url().includes("w=notch") && p.url().includes("tauri.localhost")));
  for (const [name, p] of [["notch", notch], ["main window", main]]) {
    p.on("pageerror", (e) => problem(name, `page error: ${e.message}`));
    p.on("console", (m) => m.type() === "error" && problem(name, `console: ${m.text()}`));
  }

  // ---- first start and the tour
  await sleep(4000);
  desktop("shot", `${OUT}/00-first-start.jpg`);
  const steps = await main.locator(".tour-dots button").count();
  if (!steps) problem("tour", "didn't open on the first start");
  for (let i = 0; i < steps; i++) {
    await step(`01-tour-${i + 1}`, main, ".tour", () => main.locator(".tour-dots button").nth(i).click());
    if (i === 1) {
      await sleep(1500);
      desktop("shot", `${OUT}/01-tour-notch-waving.jpg`);
    }
  }
  // Its button says Claude Code can then be answered from the notch.
  await step("01-tour-connect", main, ".tour", async () => {
    await main.locator(".tour").getByRole("button", { name: "Connect Claude Code" }).click();
    const settings = `${homedir()}/.claude/settings.json`;
    await until(10_000, "Claude Code's requests to come to the notch", () => existsSync(settings) && readFileSync(settings, "utf8").includes("PermissionRequest"));
    await until(3000, "the tour to say it's connected", () => main.locator(".tour").getByText("Connected.").count());
  });
  // The other agents are offered before a session of theirs is open.
  await step("01-tour-connect-kilo", main, ".tour", async () => {
    await main.locator(".tour").getByRole("button", { name: "Connect Kilo" }).click();
    await until(10_000, "Aru's plugin in Kilo's folder", () => existsSync(`${kilo}/plugins/aru.js`));
    await until(3000, "the tour to say which sessions ask", () => main.locator(".tour").getByText("Restart the ones already open").count());
  });
  await main.locator(".tour-foot .btn.primary").click();

  // ---- main window
  for (const name of await main.locator("nav.rail .rail-btn .grow").allInnerTexts()) {
    await step(`02-main-${slug(name)}`, main, ".app", async () => {
      await main.locator("nav.rail .rail-btn", { hasText: name }).first().click();
      console.log(`TIME  ${name} section: ${await settle(main, ".view")} ms`);
    });
  }
  // Tell us: the real browser gets the words. Nothing is submitted.
  await step("02-main-tell-us", main, ".feedback", async () => {
    await main.locator("nav.rail .rail-btn", { hasText: "Settings" }).first().click();
    await main.getByRole("button", { name: "Tell us", exact: true }).click();
    await main.locator(".feedback textarea").fill("Walkthrough & 100%");
    await main.getByRole("button", { name: "Continue in browser" }).click();
    const find = "Get-CimInstance Win32_Process | Where-Object { $_.Name -match '^(msedge|chrome|firefox).exe$' -and $_.CommandLine -match 'entry[.]' } | ForEach-Object { \"$($_.ProcessId) $($_.CommandLine)\" }";
    const opened = await until(20_000, "the browser with the form", () => execFileSync("powershell", ["-NoProfile", "-Command", find], { encoding: "utf8" }).trim());
    console.log(`BROWSER  ${opened}`);
    if (!/=Walkthrough(\+|%20)%26(\+|%20)100%25%0A%0A%28Aru/.test(opened)) problem("02-main-tell-us", "the browser got other words");
    await sleep(6000);
    desktop("shot", `${OUT}/02-main-tell-us-browser.jpg`);
    for (const line of opened.split("\n")) {
      try {
        execFileSync("taskkill", ["/PID", line.split(" ")[0], "/T", "/F"], { stdio: "ignore" });
      } catch {}
    }
    await sleep(500);
  });
  await main.locator(".feedback").getByRole("button", { name: "Close" }).click({ timeout: 3000 }).catch(() => {});
  desktop("shot", `${OUT}/02-main-on-screen.jpg`);
  await main.evaluate(() => void window.__TAURI_INTERNALS__.invoke("plugin:window|close", { label: "main" }).catch(() => {}));
  await sleep(1000);

  // ---- the notch, opened with the mouse
  const [x, y] = desktop("notch").split(" ").map(Number);
  const hovered = Date.now();
  desktop("move", x, y);
  await until(5000, "board", () => notch.locator(".board").count());
  console.log(`TIME  hover to board: ${Date.now() - hovered} ms (includes starting the mouse helper)`);
  await sleep(1200);
  desktop("shot", `${OUT}/03-board-on-screen.jpg`);
  await notch.locator("button.apps-btn").click();
  await step("03-apps", notch, ".board");
  const titles = await notch.locator(".apps-grid .app-tile span").allInnerTexts();
  await notch.locator("button.apps-btn").click();
  for (const t of titles) {
    await step(`04-panel-${slug(t)}`, notch, ".board", async () => {
      await notch.locator("button.apps-btn").click();
      await notch.locator(".apps-grid .app-tile").filter({ has: notch.getByText(t, { exact: true }) }).click();
      console.log(`TIME  ${t} panel: ${await settle(notch, ".board-body")} ms`);
      await sleep(600);
    });
  }

  // ---- what this Windows can draw of the emoji panel's own additions
  await step("04-emoji-panel", notch, ".board", async () => {
    await notch.locator("button.apps-btn").click();
    await notch.locator(".apps-grid .app-tile").filter({ has: notch.getByText("Emoji", { exact: true }) }).click();
  });
  for (const name of ["People", "Characters", "Text faces"]) {
    await step(`04-emoji-${slug(name)}`, notch, ".board", async () => {
      await notch.locator(`.emo-groups [aria-label="${name}"]`).click();
      await notch.locator('.emo-grid[aria-busy="false"]').waitFor({ timeout: 15_000 });
      const cut = await notch.locator(".emo-grid button").evaluateAll((all) => [all.length, all.filter((b) => b.scrollWidth > b.clientWidth + 1).map((b) => b.textContent)]);
      console.log(`EMOJI  ${name}: ${cut[0]} shown`);
      if (cut[1].length) problem(`emoji ${name}`, `wider than their cell: ${cut[1].join("  ")}`);
    });
  }

  // ---- More in the bottom row: point with the real mouse, then one click
  const onScreen = async (sel) => {
    const box = await sel.boundingBox();
    const at = await notch.evaluate(() => [window.screenX, window.screenY, window.devicePixelRatio]);
    return [Math.round((at[0] + box.x + box.width / 2) * at[2]), Math.round((at[1] + box.y + box.height / 2) * at[2])];
  };
  const mouseTo = async (sel) => desktop("move", ...(await onScreen(sel)));
  await step("04-more", notch, ".board", async () => {
    await mouseTo(notch.locator(".dock-more"));
    await until(3000, "More to open by pointing", () => notch.locator(".more-line").count());
    const emoji = notch.locator(".more-btn", { hasText: "Emoji" });
    await mouseTo(emoji);
    await sleep(600);
    if (!(await emoji.count())) throw new Error("More closed on the way to an icon");
    desktop("shot", `${OUT}/04-more-on-screen.jpg`);
    await emoji.click();
    await until(3000, "Emoji after one click", async () => (await notch.locator(".board-title h1").innerText()) === "Emoji");
    desktop("move", x, y);
  });

  // ---- real Claude Code asks, and Allow is pressed with the real mouse
  await step("04-claude-asks", notch, ".board", async () => {
    await notch.locator("button.apps-btn").click();
    await notch.locator(".apps-grid .app-tile").filter({ has: notch.getByText("Agents", { exact: true }) }).click();
    const asking = spawn(process.execPath, [fileURLToPath(new URL("./agents-smoke/claude.mjs", import.meta.url)), `${OUT}-first-run`], { stdio: "inherit" });
    const ended = new Promise((r) => asking.on("exit", r));
    const allow = notch.getByRole("button", { name: "Allow once" });
    await until(60_000, "Claude Code's request on the notch", () => allow.count());
    await sleep(800);
    desktop("shot", `${OUT}/04-claude-asks-on-screen.jpg`);
    desktop("click", ...(await onScreen(allow)));
    if (await ended) throw new Error("Allow was pressed, but Claude Code didn't run its command");
    desktop("move", x, y);
  });

  // ---- carry an icon out of More into the row, by way of the desktop below
  // the board (which must stay open), then carry it back
  await step("04-arrange", notch, ".board", async () => {
    const inRow = notch.locator('.dock-btn[aria-label="Emoji"]');
    const inMore = notch.locator('.more-btn[aria-label="Emoji"]');
    await mouseTo(notch.locator(".dock-more"));
    await until(3000, "More", () => inMore.count());
    await sleep(400);
    const [mx, my] = await onScreen(inMore);
    const [rx, ry] = await onScreen(notch.locator('.dock-btn[aria-label="Calendar"]'));
    desktop("drag", mx, my, rx, ry + 150, rx, ry);
    await sleep(600);
    desktop("shot", `${OUT}/04-arranged-on-screen.jpg`);
    if (!(await notch.locator(".board").count())) throw new Error("the board closed while an icon was being carried");
    if (!(await inRow.count())) throw new Error("the icon carried out of More isn't in the row");
    if ((await notch.locator(".board-title h1").innerText()) === "Calendar") throw new Error("letting go also clicked");
    const [bx, by] = await onScreen(inRow);
    desktop("drag", bx, by, mx, my);
    await sleep(600);
    if (await inRow.count()) throw new Error("the icon carried into More is still in the row");
    desktop("move", x, y);
  });

  // ---- typing in the board, then back to the app you came from
  try {
    desktop("move", x, y + 700);
    await until(5000, "board to close", async () => !(await notch.locator(".board").count()));
    const paper = spawn("notepad.exe", [], { stdio: "ignore" });
    const notepad = await until(20_000, "Notepad in front", () => {
      const t = desktop("front");
      return /notepad/i.test(t) && t;
    });
    desktop("move", x, y);
    await until(5000, "board over Notepad", () => notch.locator(".board").count());
    await sleep(800);
    await notch.locator("button.apps-btn").click();
    await notch.locator(".apps-grid .app-tile").filter({ has: notch.getByText("Notes", { exact: true }) }).click();
    const box = await notch.locator(".board textarea").first().boundingBox();
    const at = await notch.evaluate(() => [window.screenX, window.screenY, devicePixelRatio]);
    desktop("click", ...[at[0] + box.x + box.width / 2, at[1] + box.y + 30].map((v) => Math.round(v * at[2])));
    await sleep(400);
    if (!(await notch.evaluate(() => document.hasFocus() && document.activeElement?.tagName === "TEXTAREA"))) problem("typing", "clicking a note doesn't give it the keyboard");
    desktop("move", x, y + 700);
    await until(5000, "board to close after typing", async () => !(await notch.locator(".board").count()));
    await sleep(400);
    const now = desktop("front");
    console.log(`TYPING  before "${notepad}", after "${now}"`);
    if (now !== notepad) problem("typing", `the keyboard went to "${now}", not back to "${notepad}"`);
    paper.kill();
    try {
      // The new Notepad runs apart from the process that was started.
      execFileSync("taskkill", ["/IM", "notepad.exe", "/F"], { stdio: "ignore" });
    } catch {} // It was the same one: already closed.
  } catch (e) {
    problem("typing", e.message.split("\n")[0]);
    desktop("shot", `${OUT}/04-typing-stuck.jpg`);
  }
  desktop("move", x, y);
  await until(5000, "board again", () => notch.locator(".board").count());

  // ---- every tool
  const openTools = async () => {
    await notch.locator("button.apps-btn").click();
    await notch.locator(".apps-grid .app-tile").filter({ has: notch.getByText("Tools", { exact: true }) }).click();
    await sleep(400);
    // Tools comes back to the tool you had open.
    const back = notch.getByRole("button", { name: "All tools", exact: true });
    if (await back.count()) await back.click();
    await notch.locator(".tool-tile").first().waitFor({ timeout: 5000 });
  };
  await openTools();
  const ids = await notch.locator(".tool-tile:enabled").evaluateAll((all) => all.map((t) => t.dataset.tool));
  for (const id of ids) {
    try {
      if (!(await notch.locator(`[data-tool="${id}"]`).count())) await openTools();
      await notch.locator(`[data-tool="${id}"]`).click();
      await sleep(900);
      if (await notch.locator(".tool-screen-body").count()) {
        for (const f of await look(notch, ".board")) problem(`tool ${id}`, f);
        await picture(notch, `05-tool-${id}`, ".board");
        await notch.getByRole("button", { name: "All tools", exact: true }).click();
      } else {
        // It ran at once or jumped to another panel: show what a person sees.
        desktop("shot", `${OUT}/05-tool-${id}-screen.jpg`);
        desktop("key", "esc");
        await sleep(400);
        desktop("key", "esc");
        desktop("move", x, y + 700);
        await sleep(1500);
        desktop("move", x, y);
        await until(5000, "board after the tool", () => notch.locator(".board").count());
      }
    } catch (e) {
      problem(`tool ${id}`, e.message.split("\n")[0]);
      desktop("shot", `${OUT}/05-tool-${id}-stuck.jpg`);
    }
  }
} catch (e) {
  problem("walkthrough", e.message);
  desktop("shot", `${OUT}/99-stopped.jpg`);
} finally {
  await Promise.race([browser?.close(), sleep(5000)]).catch(() => {});
  try {
    execFileSync("taskkill", ["/PID", String(app.pid), "/T", "/F"], { stdio: "ignore" });
  } catch {}
  execFileSync("reg", ["delete", POLICY, "/v", "aru.exe", "/f"], { stdio: "ignore" });
}
try {
  console.log(`--- aru.log\n${readFileSync(`${process.env.APPDATA}\\dev.aru.app\\aru.log`, "utf8")}`);
} catch {}
writeFileSync(`${OUT}/problems.json`, JSON.stringify(problems, null, 2));
console.log(`${problems.length} things to look at`);
// Most of these need a person's eye. The first run with Claude Code doesn't.
if (problems.some((p) => ["walkthrough", "01-tour-connect", "01-tour-connect-kilo", "04-claude-asks"].includes(p.where))) process.exitCode = 1;
