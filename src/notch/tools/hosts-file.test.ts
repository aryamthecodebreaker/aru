// @vitest-environment jsdom
import { act, createElement } from "react";
import { createRoot } from "react-dom/client";
import { expect, it, vi } from "vitest";
import { tool } from "./hosts-file";
import { ft } from "./files/shared";

// One icon a row is most of the drawing here, and no test looks at it.
vi.mock("../../ui/icons", async (real) => ({ ...(await real<object>()), Trash2: () => null }));
vi.mock("./files/shared", () => ({ ft: vi.fn(), errText: String }));

it("keeps a space while typing a second host and saves only complete names", async () => {
  const entry = { kind: "entry", enabled: true, address: "127.0.0.1", names: ["one.test"], comment: "" };
  vi.mocked(ft).mockResolvedValueOnce({ lines: [entry], stamp: "first", path: "hosts" }).mockResolvedValueOnce("next");
  vi.stubGlobal("IS_REACT_ACT_ENVIRONMENT", true);
  const host = document.createElement("div");
  const root = createRoot(host);
  try {
    await act(async () => root.render(createElement(tool.Comp!, { go: vi.fn(), pickColor: vi.fn(), pickFont: vi.fn(), fail: vi.fn(), flash: vi.fn() })));
    const input = host.querySelector<HTMLInputElement>('[aria-label="Host names"]')!;
    const append = (suffix: string) => act(async () => {
      Object.getOwnPropertyDescriptor(HTMLInputElement.prototype, "value")!.set!.call(input, input.value + suffix);
      input.dispatchEvent(new Event("input", { bubbles: true }));
    });
    await append(" ");
    expect(input.value).toBe("one.test ");
    await append("two.test ");
    await act(async () => host.querySelector<HTMLButtonElement>("button.primary")!.click());
    expect(ft).toHaveBeenCalledWith("hosts-file", "save", {
      lines: [{ ...entry, names: ["one.test", "two.test"] }], stamp: "first",
    });
  } finally {
    await act(async () => root.unmount());
    vi.unstubAllGlobals();
  }
});

/** The tool on a made-up block list, with the few things a person does in it. */
async function openList(count: number) {
  const lines = Array.from({ length: count }, (_, i) => ({ kind: "entry", enabled: true, address: "0.0.0.0", names: [`ads${i}.test`], comment: "" }));
  vi.mocked(ft).mockReset().mockResolvedValueOnce({ lines, stamp: "first", path: "hosts" }).mockResolvedValueOnce("next");
  vi.stubGlobal("IS_REACT_ACT_ENVIRONMENT", true);
  Element.prototype.scrollIntoView = vi.fn();
  const host = document.body.appendChild(document.createElement("div"));
  const root = createRoot(host);
  const names = () => [...host.querySelectorAll<HTMLInputElement>('[aria-label="Host names"]')].map((i) => i.value);
  const click = (el: Element | null | undefined) => act(async () => (el as HTMLButtonElement).click());
  const type = (el: HTMLInputElement, text: string) => act(async () => {
    Object.getOwnPropertyDescriptor(HTMLInputElement.prototype, "value")!.set!.call(el, text);
    el.dispatchEvent(new Event("input", { bubbles: true }));
  });
  const button = (text: string) => [...host.querySelectorAll("button")].find((b) => b.textContent!.includes(text));
  const close = async () => {
    await act(async () => root.unmount());
    host.remove();
    vi.unstubAllGlobals();
  };
  await act(async () => root.render(createElement(tool.Comp!, { go: vi.fn(), pickColor: vi.fn(), pickFont: vi.fn(), fail: vi.fn(), flash: vi.fn() })));
  // An earlier test's file may still be here, unsaved or not.
  if (names().length < 200) await click(host.querySelector(".btn.ghost"));
  const filter = host.querySelector<HTMLInputElement>('[aria-label="Filter"]')!;
  return { lines, host, names, click, type, button, close, filter };
}

// Two tests, because hundreds of drawn rows take seconds on a busy Mac.
it("draws a huge list a page at a time, and still finds everything", async () => {
  const { names, click, type, button, close, filter } = await openList(1000);
  try {
    expect(names()).toHaveLength(200);
    await click(button("Show 200 more of 800"));
    expect(names()).toHaveLength(400);
    await type(filter, "ads987.");
    expect(names()).toEqual(["ads987.test"]);
  } finally {
    await close();
  }
});

it("adds, deletes and saves in a list longer than a page", async () => {
  const { lines, host, names, click, type, button, close, filter } = await openList(250);
  try {
    await type(filter, "ads237.");
    expect(names()).toEqual(["ads237.test"]);

    // New entries show at the end, with the cursor in them, however long the list.
    await click(button("Add"));
    expect(filter.value).toBe("");
    expect(names()).toHaveLength(201);
    const made = document.activeElement as HTMLInputElement;
    expect(host.querySelector(".hosts-list")!.lastElementChild!.contains(made)).toBe(true);
    await type(made, "new.test");
    await click(button("Add"));
    expect(names().slice(-2)).toEqual(["new.test", ""]);
    await click(host.querySelector('.hosts-list > :last-child [aria-label="Delete entry"]'));
    expect(names()).toHaveLength(201);
    // Deleting an old one keeps the new one in sight.
    await click(host.querySelector('[aria-label="Delete entry"]'));
    expect(names()[200]).toBe("new.test");
    expect(names()[0]).toBe("ads1.test");

    await click(host.querySelector("button.primary"));
    expect(ft).toHaveBeenLastCalledWith("hosts-file", "save", {
      lines: [...lines.slice(1), { ...lines[0], address: "127.0.0.1", names: ["new.test"] }], stamp: "first",
    });
  } finally {
    await close();
  }
}, 20_000); // hundreds of rows drawn several times: 6 s on a busy Mac

it("takes a whole pasted line in either box, and says what's missing", async () => {
  const { host, names, click, type, button, close } = await openList(250);
  const address = () => host.querySelector<HTMLInputElement>('.hosts-list > :last-child [aria-label="Address"]')!;
  const last = () => [address().value, names().slice(-1)[0], host.querySelector<HTMLInputElement>('.hosts-list > :last-child [aria-label="Note"]')!.value];
  try {
    await click(button("Add"));
    expect(host.textContent).toContain("Type a host name beside 127.0.0.1");
    await type(address(), "10.0.0.5 nas.test box.test # at home");
    expect(last()).toEqual(["10.0.0.5", "nas.test box.test", "at home"]);
    await type(document.activeElement as HTMLInputElement, "::1 six.test");
    expect(last()).toEqual(["::1", "six.test", "at home"]);
    await type(address(), "");
    expect(host.textContent).toContain("“six.test” needs an IP address in its first box, like 127.0.0.1.");
    await type(address(), "127.0.0.1");
    await act(async () => address().dispatchEvent(new KeyboardEvent("keydown", { key: " ", bubbles: true })));
    expect((document.activeElement as HTMLInputElement).value).toBe("six.test");
    expect(host.querySelector<HTMLButtonElement>("button.primary")!.disabled).toBe(false);
  } finally {
    await click(host.querySelector('.hosts-list > :last-child [aria-label="Delete entry"]'));
    await close();
  }
}, 20_000);
