import { createElement } from "react";
import { renderToStaticMarkup } from "react-dom/server";
import { afterEach, expect, it, vi } from "vitest";

const UA = {
  mac: { platform: "MacIntel", userAgent: "Mozilla/5.0 (Macintosh; Intel Mac OS X 14_0)" },
  linux: { platform: "Linux x86_64", userAgent: "Mozilla/5.0 (X11; Linux x86_64)" },
  windows: { platform: "Win32", userAgent: "Mozilla/5.0 (Windows NT 10.0; Win64; x64)" },
};

afterEach(() => {
  vi.unstubAllGlobals();
  vi.resetModules();
});

async function keepAwakeCopy(nav: { platform: string; userAgent: string }) {
  vi.stubGlobal("navigator", nav);
  vi.resetModules();
  const { ControlsPanel } = await import("./system");
  return renderToStaticMarkup(createElement(ControlsPanel));
}

it("does not call a Linux computer a PC in the keep-awake copy", async () => {
  const html = await keepAwakeCopy(UA.linux);
  expect(html).toContain("Screen and computer sleep as usual.");
  expect(html).not.toContain("Screen and PC sleep");
});

it("says Mac in the keep-awake copy on macOS", async () => {
  const html = await keepAwakeCopy(UA.mac);
  expect(html).toContain("Screen and Mac sleep as usual.");
});

it("keeps PC in the keep-awake copy on Windows", async () => {
  const html = await keepAwakeCopy(UA.windows);
  expect(html).toContain("Screen and PC sleep as usual.");
});
