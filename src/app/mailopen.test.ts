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
const press = (k: string) => settle(() => void host.dispatchEvent(new KeyboardEvent("keydown", { key: k, bubbles: true })));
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
