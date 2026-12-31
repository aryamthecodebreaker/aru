// The cat in Claude Code's terminal (src-tauri/src/terminal_cat/cat.js), with
// a stand-in for Claude Code. The real one: scripts/verify/claude.py terminal-cat.
import { describe, expect, it, vi } from "vitest";
import { DOT_DEFAULT, posesOf } from "./dotlook";

type Hook = ($: unknown, e: Record<string, unknown>, next: (e: unknown) => unknown) => Promise<unknown>;

async function claude(drawing: () => string, settings = {}) {
  vi.resetModules();
  // toBase64 is newer than some Node versions; the test only needs the cells.
  Object.assign(Uint8Array.prototype, { toBase64(this: Uint8Array) { return this; } });
  // @ts-expect-error a plain script, written for Claude Code
  const { register } = await import("../../src-tauri/src/terminal_cat/cat.js");
  const hooks: Record<string, Hook> = {};
  register((name: string, a: Hook | object, b?: Hook) => (hooks[name] = b ?? (a as Hook)));
  let timers: { ms: number; fn: () => void }[] = [];
  let asked = 0; // for a new picture
  const $ = {
    plugin: { root: "/cat" },
    fs: { read: async () => drawing() },
    settings: { read: async () => settings },
    clock: { after: (ms: number, fn: () => void) => { const t = { ms, fn }; timers.push(t); return { cancel: () => (timers = timers.filter((x) => x !== t)) }; } },
    ui: { invalidate: () => void asked++, resolve: () => ({ Raster: (p: object) => p }) },
  };
  const e = { surface: "terminal", props: { bodyColumns: 80, maxRows: 20, hasSurvey: false }, viewport: { rows: 40 } };
  const next = (x: unknown) => ({ passed: x });
  const draw = async (more = {}) => {
    const r = (await hooks["ui.render"]($, { ...e, ...more }, next)) as { cells?: Uint8Array };
    if (!r.cells) return null;
    const cells = new Uint32Array(r.cells.buffer);
    return Array.from({ length: 4 }, (_, y) => Array.from({ length: 30 }, (_, x) => String.fromCodePoint(cells[(y * 30 + x) * 3])).join("").trimEnd());
  };
  const send = (name: string, ev = {}) => hooks[name]($, ev, next);
  /** Lets the pictures run out; gives how many there were. */
  const settle = () => {
    let n = 0;
    for (let t; (t = timers.find((x) => x.ms < 1000)) && n < 200; n++) {
      timers = timers.filter((x) => x !== t);
      t.fn();
    }
    return n;
  };
  const nap = () => timers.splice(0).forEach((t) => t.fn());
  return { send, draw, settle, nap, asked: () => asked };
}

const cat = (more = {}) => JSON.stringify({ name: "", color: "", poses: posesOf(DOT_DEFAULT), ...more });

describe("the cat in the terminal", () => {
  it("walks in, types along, cheers, naps, and always comes to rest", async () => {
    const c = await claude(() => cat({ name: "Mochi" }));
    await c.send("session.start");
    await c.draw();
    expect(c.settle()).toBeLessThan(20);
    expect(await c.draw()).toEqual(["  ▄       ▄", "  ██▄▄▄▄▄██  Mochi", "  ██▄███▄██", "   ██▀▀▀██"]);
    await c.send("turn.start", { text: "hi" });
    for (let i = 0; i < 50; i++) await c.send("tool.call", { tool: "Bash" });
    expect(c.settle()).toBeLessThan(20);
    expect((await c.draw())?.[1]).toContain("</>");
    await c.send("turn.complete", { reason: "answer" });
    c.settle();
    expect((await c.draw())?.[1]).toContain("done");
    c.nap();
    c.settle();
    expect((await c.draw())?.[1]).toContain("z Z z");
  });

  it("asks to be drawn once its drawing is read, as the row may have come first", async () => {
    const c = await claude(() => cat());
    expect(await c.draw()).toBeNull();
    await c.send("session.start");
    expect(c.asked()).toBe(1);
    expect(await c.draw()).not.toBeNull();
  });

  it("hands every event on as it came", async () => {
    const c = await claude(() => cat());
    for (const name of ["session.start", "turn.start", "tool.call", "turn.complete"]) {
      const e = { command: "ls" };
      expect(await c.send(name, e)).toEqual({ passed: e });
    }
  });

  it("goes with the next message once it's switched off, and copes with a broken drawing", async () => {
    let file = cat();
    const c = await claude(() => file);
    await c.send("session.start");
    expect(await c.draw()).not.toBeNull();
    for (const bad of ["", "{}", cat({ poses: { ...posesOf(DOT_DEFAULT), nap: ["#"] } })]) {
      file = bad;
      await c.send("turn.start", { text: "hi" });
      expect(await c.draw()).toBeNull();
    }
  });

  it("leaves small terminals and other windows alone, and holds still when asked to", async () => {
    const c = await claude(() => cat(), { prefersReducedMotion: true });
    await c.send("session.start");
    expect(await c.draw({ surface: "desktop" })).toBeNull();
    expect(await c.draw({ viewport: { rows: 12 } })).toBeNull();
    await c.draw();
    await c.send("turn.complete", { reason: "answer" });
    expect(c.settle()).toBe(0);
    expect((await c.draw())?.[1]).toContain("done");
  });
});
