// @vitest-environment jsdom
import { act, createElement } from "react";
import { createRoot } from "react-dom/client";
import { afterEach, beforeEach, expect, it, vi } from "vitest";
import type { MailPage } from "../lib/api";

// Every mail list asked of the server, waiting for the test to answer it.
const asked = vi.hoisted(() => [] as { q: string; answer: (p: unknown) => void }[]);
const heard = vi.hoisted(() => new Map<string, (p: unknown) => void>());
const kept = vi.hoisted(() => ({ list: null as unknown }));
vi.mock("../lib/api", () => {
  const api: Record<string, unknown> = {
    settingsAll: async () => ({}),
    accounts: async () => [{ email: "alex@example.com", color: "#5aa9ff" }],
    mailList: (_: unknown, q: string) => new Promise((answer) => asked.push({ q, answer })),
    // As in Rust: only the view it was kept for.
    mailLast: async (_: unknown, q: string) => (q === "in:inbox category:primary" ? kept.list : null),
  };
  return { api, errText: String, on: (name: string, fn: (p: unknown) => void) => (heard.set(name, fn), () => {}) };
});

let host: HTMLElement;
let root: ReturnType<typeof createRoot>;
const settle = (fn = () => {}) =>
  act(async () => {
    fn();
    await new Promise((r) => setTimeout(r, 20));
  });
const list = (...ids: string[]): MailPage => ({
  messages: ids.map((id, i) => ({ account: "alex@example.com", id, thread_id: id, from: "sam@example.com", from_name: "Sam", subject: id, snippet: "", date: Date.now() - i * 60_000, unread: false, starred: false, has_attachment: false })),
  pages: {},
  errors: {},
});
const rows = () => [...host.querySelectorAll(".mail-subj")].map((e) => e.textContent);
const busy = () => host.querySelector(".mail-rows")!.getAttribute("aria-busy");

beforeEach(async () => {
  Object.assign(globalThis, { IS_REACT_ACT_ENVIRONMENT: true });
  asked.length = 0;
  vi.resetModules(); // a new window remembers nothing
  const { InboxView } = await import("./Inbox");
  host = document.body.appendChild(document.createElement("div"));
  root = createRoot(host);
  kept.list = list("Kept 1", "Kept 2");
  await settle(() => root.render(createElement(InboxView, { account: "alex@example.com", message: null, unread: [], onCount: () => {}, onAccount: () => {}, goSettings: () => {} })));
});
afterEach(() => {
  act(() => root.unmount());
  host.remove();
});

it("shows the kept list while the mail server is asked, once", async () => {
  expect(rows()).toEqual(["Kept 1", "Kept 2"]);
  expect(busy()).toBe("true");
  expect(asked).toHaveLength(1);
  await settle(() => asked[0].answer(list("New", "Kept 1")));
  expect(rows()).toEqual(["New", "Kept 1"]);
  expect(busy()).toBe("false");
  expect(asked).toHaveLength(1);
});

it("keeps it, under the error, when there is no connection", async () => {
  await settle(() => asked[0].answer({ messages: [], pages: {}, errors: { "alex@example.com": "offline" } }));
  expect(rows()).toEqual(["Kept 1", "Kept 2"]);
  expect(host.querySelector(".notice")).toBeTruthy();
});

it("drops it once the account was signed out", async () => {
  await settle(() => asked[0].answer({ messages: [], pages: {}, errors: { "alex@example.com": "SIGN_IN_AGAIN" } }));
  expect(rows()).toEqual([]);
  expect(host.querySelector(".notice")).toBeTruthy();
});

it("drops a list already on screen when a later mail check finds it signed out", async () => {
  await settle(() => asked[0].answer(list("New")));
  await settle(() => heard.get("mail:unread")!([{ account: "alex@example.com", primary: 0, inbox: 0, error: "offline: x" }]));
  expect(rows()).toEqual(["New"]);
  await settle(() => heard.get("mail:unread")!([{ account: "alex@example.com", primary: 0, inbox: 0, error: "SIGN_IN_AGAIN" }]));
  expect(rows()).toEqual([]);
  expect(host.querySelector(".notice")).toBeTruthy();
});

it("never shows it under another folder once that has answered", async () => {
  await settle(() => [...host.querySelectorAll("button")].find((b) => b.textContent === "Starred")!.click());
  expect(asked.map((a) => a.q)).toEqual(["in:inbox category:primary", "is:starred"]);
  expect(host.querySelector(".mail-rows.stale")).toBeTruthy();
  await settle(() => asked[1].answer(list("Star")));
  await settle(() => asked[0].answer(list("Late")));
  expect(rows()).toEqual(["Star"]);
});
