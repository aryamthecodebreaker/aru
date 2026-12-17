// Bugs reported 16 Dec, checked against the code before fixing.
import { describe, expect, it } from "vitest";
import { gcalSettingsFor } from "../app/AddAccount";
import { calc } from "./calc";
import { relative } from "./format";
import { looksLikeDomain } from "./fuzzy";

describe("16 Dec bug reports", () => {
  it("Google Calendar settings link uses base64url", () => {
    const u = gcalSettingsFor("zoë.q@gmail.com");
    const id = /settings\/calendar\/([^?]+)\?/.exec(u)![1];
    expect(id).not.toMatch(/[+/]/);
    expect(id).toBe("em_Dqy5xQGdtYWlsLmNvbQ");
    expect(gcalSettingsFor("tilde~user@gmail.com")).not.toMatch(/settings\/calendar\/[^?]*\+/);
  });

  it("per cent of binds only to its own number", () => {
    expect(calc("50% of 80 + 20")).toBe(60);
    expect(calc("15% of 80")).toBe(12);
    expect(calc("15% of (80 + 20)")).toBe(15);
  });

  it("adding or taking a per cent is a per cent of what's before", () => {
    expect(calc("100 - 20%")).toBe(80);
    expect(calc("100 + 10%")).toBeCloseTo(110);
    expect(calc("200 * 15%")).toBe(30);
    expect(calc("10 % 3")).toBe(1);
  });

  it("shows minutes under a day", () => {
    const now = new Date(2026, 11, 16, 12).getTime();
    expect(relative(now + 90 * 60_000, now)).toBe("in 1h 30m");
    expect(relative(now + 89 * 60_000, now)).toBe("in 1h 29m");
    expect(relative(now + 120 * 60_000, now)).toBe("in 2h");
    expect(relative(now + 45 * 60_000, now)).toBe("in 45m");
  });

  it("an archive name isn't a website", () => {
    expect(looksLikeDomain("my-file.tar.gz")).toBe(false);
    expect(looksLikeDomain("github.com")).toBe(true);
  });
});
