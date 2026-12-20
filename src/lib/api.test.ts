import { describe, expect, it, vi } from "vitest";

const { listen } = vi.hoisted(() => ({ listen: vi.fn() }));
vi.mock("@tauri-apps/api/event", () => ({ listen }));
vi.mock("@tauri-apps/api/core", () => ({ invoke: vi.fn() }));

import { on } from "./api";

describe("on", () => {
  it("keeps a failed subscription from becoming an unhandled rejection", async () => {
    listen.mockRejectedValueOnce(new Error("event plugin unavailable"));
    const unsubscribe = on("tick", () => {});
    await new Promise((resolve) => setTimeout(resolve, 0));
    expect(() => unsubscribe()).not.toThrow();
  });
});
