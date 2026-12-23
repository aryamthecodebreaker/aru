// @vitest-environment jsdom
import { createElement, useLayoutEffect, type ComponentType } from "react";
import { createRoot } from "react-dom/client";
import { expect, it, vi } from "vitest";
import { later } from "./later";

it("shows a part that arrives just as it is first drawn", async () => {
  let arrive = (_: ComponentType) => {};
  const Part = later(() => new Promise<ComponentType>((r) => (arrive = r)));
  void Part.load(); // the pointer is on its button
  const Window = () => {
    // After the first draw, before the part's own effect has run.
    useLayoutEffect(() => arrive(() => "here"), []);
    return createElement(Part);
  };
  const host = document.createElement("div");
  const root = createRoot(host);
  root.render(createElement(Window));
  await vi.waitFor(() => expect(host.textContent).toBe("here"));
  root.unmount();
});
