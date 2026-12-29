// Takes the Store listing's pictures from demo mode, so they show the Aru of
// today and only made-up data.
//
//   npx vite --port 1420 &
//   node packaging/store/shots.mjs
import { readFileSync } from "node:fs";
import { createRequire } from "node:module";
import { dirname, join } from "node:path";
import { fileURLToPath } from "node:url";

const { chromium } = await import("playwright").catch(() => createRequire(import.meta.url)("playwright"));
const here = dirname(fileURLToPath(import.meta.url));
const CLOCK = new Date("2026-12-09T09:41:00");
const DESK = `html{background:radial-gradient(120% 90% at 50% 0%,#3f6df2 0%,#1c3fb4 45%,#0b1a55 100%) !important}
body,#root{background:transparent !important}`;

const browser = await chromium.launch();
async function shot(name, query, run) {
  const ctx = await browser.newContext({
    // 1920 x 1080 either way; the board fills more of its picture.
    viewport: query ? { width: 960, height: 540 } : { width: 1280, height: 720 },
    deviceScaleFactor: query ? 2 : 1.5,
    userAgent: "Mozilla/5.0 (Windows NT 10.0; Win64; x64) Chrome/140",
  });
  await ctx.addInitScript(() => Object.defineProperty(navigator, "platform", { get: () => "Win32" }));
  const page = await ctx.newPage();
  await page.clock.install({ time: CLOCK });
  await page.goto(`http://localhost:1420/dev/demo/?${query}`);
  await page.waitForTimeout(800);
  if (query) await page.addStyleTag({ content: DESK });
  await run(page);
  // The LED text slides in, and pointing at things shows tips.
  await page.mouse.move(2, 2);
  await page.clock.runFor(4000);
  await page.waitForTimeout(400);
  await page.screenshot({ path: join(here, `${name}.png`) });
  await ctx.close();
  console.log(name);
}
const board = (panel) => async (page) => {
  await page.evaluate(() => window.__aruEmit("notch:hover", true));
  await page.waitForTimeout(500);
  if (!panel) return;
  await page.locator("button.apps-btn").click();
  await page.locator(".apps-grid .app-tile", { hasText: panel }).first().click();
};
const section = (name) => (page) => page.locator("nav.rail").getByRole("button", { name }).first().click();

await shot("screenshot-1-home", "w=notch", board());
await shot("screenshot-2-agents", "w=notch", board("Agents"));
await shot("screenshot-3-tools", "w=notch", board("Tools"));
await shot("screenshot-4-calendar", "w=notch", board("Calendar"));
await shot("screenshot-5-inbox", "", async (page) => {
  await section("Inbox")(page);
  await page.getByText("Jonah Park").first().click();
});
await shot("screenshot-6-week", "", section("Calendar"));
await shot("screenshot-7-ai-usage", "", section("AI usage"));

// The Store's app tile: 300 x 300.
const page = await browser.newPage({ viewport: { width: 300, height: 300 } });
const icon = readFileSync(join(here, "../../src-tauri/icons/icon.png")).toString("base64");
await page.setContent(`<body style="margin:0"><img width=300 height=300 src="data:image/png;base64,${icon}">`);
await page.screenshot({ path: join(here, "tile-300.png"), omitBackground: true });
await browser.close();
