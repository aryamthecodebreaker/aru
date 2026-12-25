// @vitest-environment jsdom
import { act, createElement } from "react";
import { createRoot } from "react-dom/client";
import { afterEach, beforeEach, expect, it, vi } from "vitest";

type Call = { what: string; ok: (v?: unknown) => void; no: (e: string) => void };
// Everything asked of the mail server, in order, waiting for the test to answer.
const calls = vi.hoisted(() => [] as Call[]);
vi.mock("../lib/api", () => {
  const ask = (what: string) => new Promise((ok, no) => calls.push({ what, ok, no }));
  const mail = (id: string) => ({ account: "alex@example.com", id, thread_id: id, from: "sam@example.com", from_name: "Sam", subject: id, snippet: "", date: 1_790_000_000_000 - Number(id.slice(1)) * 60_000, unread: true, starred: false, has_attachment: false });
  const api: Record<string, unknown> = {
    settingsAll: async () => ({}),
    accounts: async () => [{ email: "alex@example.com", color: "#5aa9ff" }],
    mailLast: async () => null,
    mailList: async () => ({ messages: ["m1", "m2", "m3", "m4"].map(mail), pages: {}, errors: {} }),
    mailOpen: (_: string, id: string) => ask(`open ${id}`),
    mailAhead: (_: string, id: string) => ask(`ahead ${id}`),
    mailModify: (_: string, id: string, add: string[], remove: string[]) => ask(`${id} +${add} -${remove}`),
  };
  return { api, errText: String, on: () => () => {} };
});

let host: HTMLElement;
let root: ReturnType<typeof createRoot>;
const onCount = vi.fn();
const settle = (fn: () => void = () => {}) =>
  act(async () => {
    fn();
    await new Promise((r) => setTimeout(r, 20));
  });
const key = (k: string) => void host.dispatchEvent(new KeyboardEvent("keydown", { key: k, bubbles: true }));
const press = (k: string) => settle(() => key(k));
/** The page's clock moves on by `ms`, after `fn`. */
const later = (ms: number, fn: () => void = () => {}) =>
  act(async () => {
    fn();
    await vi.advanceTimersByTimeAsync(ms);
  });
const asked = () => calls.map((c) => c.what);
const last = (what: string) => calls.filter((c) => c.what === what).slice(-1)[0];
const body = (id: string, mark_read = true) => ({ summary: { id, from: "sam@example.com" }, to: "", cc: "", html: `<p>Text of ${id}</p>`, text: "", attachments: [], web_url: "", mark_read });
const shown = () => host.querySelector("iframe")?.getAttribute("srcdoc") ?? "";
const unread = () => [...host.querySelectorAll(".mail-row.unread .mail-subj")].map((e) => e.textContent);

beforeEach(async () => {
  Object.assign(globalThis, { IS_REACT_ACT_ENVIRONMENT: true });
  Element.prototype.scrollIntoView = () => {};
  calls.length = 0;
  onCount.mockClear();
  vi.resetModules(); // a new window remembers nothing
  const { InboxView } = await import("./Inbox");
  host = document.body.appendChild(document.createElement("div"));
  root = createRoot(host);
  await settle(() => root.render(createElement(InboxView, { account: "alex@example.com", message: null, unread: [], onCount, onAccount: () => {}, goSettings: () => {} })));
  expect(unread()).toEqual(["m1", "m2", "m3", "m4"]);
});
afterEach(() => {
  vi.useRealTimers();
  act(() => root.unmount());
  host.remove();
});

it("shows the text before the server has marked it read", async () => {
  await press("j");
  await settle(() => last("open m1").ok(body("m1")));
  expect(shown()).toContain("Text of m1");
  expect(asked()).toEqual(["open m1", "m1 + -UNREAD"]);
  expect(unread()).toContain("m1");
  expect(onCount).not.toHaveBeenCalled();
  await settle(() => last("m1 + -UNREAD").ok());
  expect(unread()).not.toContain("m1");
  expect(onCount.mock.calls).toEqual([["alex@example.com", -1]]);
});

it("leaves it unread, here and in the count, when the server refuses", async () => {
  await press("j");
  await settle(() => last("open m1").ok(body("m1")));
  await settle(() => last("m1 + -UNREAD").no("offline"));
  expect(shown()).toContain("Text of m1");
  expect(unread()).toContain("m1");
  expect(onCount).not.toHaveBeenCalled();
});

it("counts every mail read on the way when moving on quickly", async () => {
  await press("j");
  await settle(() => last("open m1").ok(body("m1")));
  await press("j");
  await settle(() => last("open m2").ok(body("m2")));
  await settle(() => last("m2 + -UNREAD").ok());
  await settle(() => last("m1 + -UNREAD").ok());
  expect(unread()).toEqual(["m3", "m4"]);
  expect(onCount).toHaveBeenCalledTimes(2);
});

it("marks unread after the server has marked it read, never the other way round", async () => {
  await press("j");
  await settle(() => last("open m1").ok(body("m1")));
  await press("u");
  expect(asked()).toEqual(["open m1", "m1 + -UNREAD"]);
  await settle(() => last("m1 + -UNREAD").ok());
  expect(asked().slice(-1)[0]).toBe("m1 +UNREAD -");
  await settle(() => last("m1 +UNREAD -").ok());
  expect(unread()).toContain("m1");
  expect(onCount).not.toHaveBeenCalled();
});

it("asks nothing more for a mail that is already marked", async () => {
  await press("j");
  await settle(() => last("open m1").ok(body("m1", false)));
  expect(asked()).toEqual(["open m1"]);
  expect(unread()).not.toContain("m1");
  expect(onCount).toHaveBeenCalledTimes(1);
});

/** m1 is open and read, half a second has passed: m2 is being read ahead. */
const readingFirst = async () => {
  vi.useFakeTimers({ toFake: ["setTimeout", "clearTimeout", "Date"] });
  await later(20, () => key("j"));
  await later(20, () => last("open m1").ok(body("m1", false)));
  expect(asked()).toEqual(["open m1"]);
  await later(500);
  expect(asked()).toEqual(["open m1", "ahead m2"]);
};

it("reads the next mail ahead, shows it at once and only then marks it read", async () => {
  await readingFirst();
  await later(5000, () => last("ahead m2").ok(body("m2")));
  expect(asked()).toEqual(["open m1", "ahead m2"]);
  expect(unread()).toEqual(["m2", "m3", "m4"]);
  act(() => key("j"));
  expect(shown()).toContain("Text of m2");
  await later(20);
  expect(asked()).toEqual(["open m1", "ahead m2", "m2 + -UNREAD"]);
  await later(20, () => last("m2 + -UNREAD").ok());
  expect(unread()).toEqual(["m3", "m4"]);
  expect(onCount).toHaveBeenCalledTimes(2);
});

it("waits for one still on its way instead of asking twice", async () => {
  await readingFirst();
  await later(20, () => key("j"));
  await later(20, () => last("ahead m2").ok(body("m2", false)));
  expect(shown()).toContain("Text of m2");
  expect(asked()).toEqual(["open m1", "ahead m2"]);
});

it.each([
  ["was refused", async () => later(20, () => last("ahead m2").no("offline"))],
  ["wasn't allowed", async () => later(20, () => last("ahead m2").ok(null))],
  ["never came", async () => later(3000)],
  ["gets stuck", async () => {}, 3000],
])("opens a mail as usual when reading ahead %s", async (_, trouble, wait = 20) => {
  await readingFirst();
  await trouble();
  await later(20, () => key("j"));
  await later(wait);
  expect(asked()).toEqual(["open m1", "ahead m2", "open m2"]);
  await later(20, () => last("open m2").ok(body("m2", false)));
  expect(shown()).toContain("Text of m2");
});

it("asks again for a mail read ahead a while ago, with its text showing", async () => {
  await readingFirst();
  await later(60_000, () => last("ahead m2").ok(body("m2")));
  await later(20, () => key("j"));
  expect(shown()).toContain("Text of m2");
  expect(asked().slice(2)).toEqual(["open m2"]);
  // Deleted elsewhere meanwhile: it isn't marked, and the text stays.
  await later(1000, () => last("open m2").no("Not found"));
  expect(shown()).toContain("Text of m2");
  expect(unread()).toContain("m2");
});

it("reads nothing ahead for mails skipped past, and only one ahead", async () => {
  vi.useFakeTimers({ toFake: ["setTimeout", "clearTimeout", "Date"] });
  for (const id of ["m1", "m2", "m3"]) {
    await later(20, () => key("j"));
    await later(400, () => last(`open ${id}`).ok(body(id, false)));
  }
  await later(60_000);
  expect(asked()).toEqual(["open m1", "open m2", "open m3", "ahead m4"]);
  // Going back asks for nothing ahead: those are here already.
  await later(20, () => key("k"));
  await later(5000, () => last("open m2").ok(body("m2", false)));
  expect(asked()).toEqual(["open m1", "open m2", "open m3", "ahead m4", "open m2"]);
});

it("reads ahead what the list shows next, after a mail is binned", async () => {
  await readingFirst();
  await later(20, () => last("ahead m2").ok(body("m2", false)));
  await later(20, () => key("#"));
  await later(500);
  expect(shown()).toContain("Text of m2");
  expect(asked()).toEqual(["open m1", "ahead m2", "m1 +TRASH -", "ahead m3"]);
});
