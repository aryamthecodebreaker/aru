// @vitest-environment jsdom
import { act, createElement, type ReactNode } from "react";
import { createRoot } from "react-dom/client";
import { afterEach, beforeEach, expect, it, vi } from "vitest";
import type { MessageSummary, Txn } from "../lib/api";

// A transaction writes one time and a mail in the list one date, and nothing
// else in these views does: counting them counts the rows drawn.
const drawn = vi.hoisted(() => ({ txns: 0, mails: 0 }));
vi.mock("../lib/format", async (real) => ({
  ...(await real<typeof import("../lib/format")>()),
  time: () => (drawn.txns++, "14:05"),
  mailDate: () => (drawn.mails++, "14:05"),
}));
const answers = vi.hoisted(() => ({}) as Record<string, unknown>);
vi.mock("../lib/api", () => ({
  // A new copy each time, as the real backend gives.
  api: new Proxy({}, { get: (_, name: string) => async () => structuredClone(answers[name] ?? null) }),
  errText: String,
  on: () => () => {},
}));
vi.mock("../ui/Led", () => ({ Led: () => null }));

import { InboxView } from "./Inbox";
import { MoneyView } from "./Money";

const N = 30;
let host: HTMLElement;
let root: ReturnType<typeof createRoot>;
const settle = (fn = () => {}) =>
  act(async () => {
    fn();
    await new Promise((r) => setTimeout(r, 20));
  });
const show = (view: ReactNode) => settle(() => root.render(view));
const click = (el: Element) => settle(() => el.dispatchEvent(new MouseEvent("click", { bubbles: true })));

beforeEach(() => {
  Object.assign(globalThis, { IS_REACT_ACT_ENVIRONMENT: true });
  Element.prototype.scrollIntoView = () => {};
  answers.settingsAll = {};
  answers.accounts = [{ email: "alex@example.com", color: "#5aa9ff", calendar_default: true }];
  host = document.body.appendChild(document.createElement("div"));
  root = createRoot(host);
});
afterEach(() => {
  act(() => root.unmount());
  host.remove();
});

it("draws only the transaction that changed", async () => {
  const list = Array.from({ length: N }, (_, id): Txn => ({ id, account: "alex@example.com", msg_id: `x${id}`, date: Date.now() / 1000 - id * 9000, amount_minor: 1000, currency: "INR", direction: "out", counterparty: `Shop ${id}`, category: "Food", source: "email", subject: "", period: null, hidden: false }));
  Object.assign(answers, { moneyList: list, moneySummary: { totals: [], categories: [] }, subs: [] });
  await show(createElement(MoneyView));
  expect(host.querySelectorAll(".t-who")).toHaveLength(N);

  drawn.txns = 0;
  answers.moneyList = list.map((t) => (t.id === 4 ? { ...t, direction: "in" } : t));
  await click(host.querySelector('[aria-label="Mark Shop 4 as money in"]')!);
  expect(host.querySelector('[aria-label="Mark Shop 4 as money out"]')).toBeTruthy();
  expect(drawn.txns).toBe(1);

  // A refresh that says something else about a row does draw it.
  answers.moneyList = list.map((t) => (t.id === 7 ? { ...t, hidden: true } : t));
  await click(host.querySelector(`[aria-label="Don't count Shop 9"]`)!);
  expect(host.querySelectorAll(".t-who")).toHaveLength(N - 1);
  expect(host.querySelector('[aria-label*="Shop 7"]')).toBeNull();
  expect(host.querySelector('[aria-label="Mark Shop 4 as money in"]')).toBeTruthy();
});

it("says which other inboxes the figures count", async () => {
  const txn = (id: number, account: string): Txn => ({ id, account, msg_id: `x${id}`, date: Date.now() / 1000 - id * 60, amount_minor: 1000, currency: "INR", direction: "out", counterparty: "Shop", category: "Food", source: "email", subject: "", period: null, hidden: false });
  Object.assign(answers, { moneyList: [txn(1, "alex@example.com")], moneySummary: { totals: [], categories: [] }, subs: [] });
  answers.accounts = [{ email: "alex@example.com", color: "#5aa9ff", calendar_default: true }, { email: "work@example.com", color: "#5fd39a", calendar_default: false }];
  await show(createElement(MoneyView));
  expect(host.querySelector(".money-also")).toBeNull();
  answers.moneyList = [txn(1, "alex@example.com"), txn(2, "work@example.com")];
  await show(null);
  await show(createElement(MoneyView));
  expect(host.querySelector(".money-also")?.textContent).toContain("Also counts what Aru read from work@example.com");
});

const mail = Array.from({ length: N }, (_, i): MessageSummary => ({ account: "alex@example.com", id: `m${i}`, thread_id: `t${i}`, from: "sam@example.com", from_name: "Sam", subject: `Mail ${i}`, snippet: "", date: Date.now() - i * 60_000, unread: false, starred: false, has_attachment: false }));
const inbox = () => createElement(InboxView, { account: "alex@example.com", message: null, unread: [], onCount: () => {}, onAccount: () => {}, goSettings: () => {} });
const refresh = () => click(host.querySelector('[aria-label="Refresh"]')!);

it("draws only the mail that was opened or left", async () => {
  answers.mailList = { messages: mail, pages: {}, errors: {} };
  await show(inbox());
  const rows = () => [...host.querySelectorAll("button.mail-row")];
  expect(rows()).toHaveLength(N);
  await click(rows()[2]);
  drawn.mails = 0;
  await click(rows()[3]);
  expect(rows()[3].getAttribute("aria-current")).toBe("true");
  expect(drawn.mails).toBe(2);

  drawn.mails = 0;
  answers.mailList = { messages: mail.map((m, i) => (i === 5 ? { ...m, starred: true } : m)), pages: {}, errors: {} };
  await refresh();
  expect(rows()[5].querySelector(".star")).toBeTruthy();
  expect(drawn.mails).toBe(1);
});

it("keeps the mail it has when a refresh can't reach the server", async () => {
  answers.accounts = ["alex@example.com", "sam@example.com"].map((email) => ({ email, color: "#5aa9ff" }));
  const other = mail.map((m) => ({ ...m, account: "sam@example.com" }));
  const place = { "alex@example.com": "2" };
  answers.mailList = { messages: [...mail, ...other], pages: place, errors: {} };
  const both = () => createElement(InboxView, { ...inbox().props, account: "all" });
  await show(both());
  const rows = () => host.querySelectorAll("button.mail-row").length;
  expect(rows()).toBe(2 * N);

  // One account is out of reach, and the other lost a mail.
  answers.mailList = { messages: other.slice(1), pages: {}, errors: { "alex@example.com": "offline" } };
  await refresh();
  expect(rows()).toBe(2 * N - 1);
  expect(host.textContent).toContain("Load older mail");

  // Both, and again after a visit elsewhere.
  answers.mailList = { messages: [], pages: {}, errors: { "alex@example.com": "offline", "sam@example.com": "offline" } };
  await refresh();
  await show(null);
  await show(both());
  expect(rows()).toBe(2 * N - 1);

  // Back online, an empty inbox is empty.
  answers.mailList = { messages: [], pages: {}, errors: {} };
  await refresh();
  expect(rows()).toBe(0);
});
