import { expect, it } from "vitest";
import type { ClaudeStats } from "./api";
import { folderOf, ticketLines } from "./ticket";

const now = new Date(2026, 11, 28, 18).getTime();
const day = "2026-12-28";
const claude = (messages: number, streak: number) => ({ today: { messages }, streak, projects_today: [{ project: "secret-client", messages }] }) as unknown as ClaudeStats;

it("prints counts, never names", () => {
  const lines = ticketLines({ now, week: [{ day, seconds: 23_040 }], apps: [{ app: "x", name: "Private App", seconds: 900 }, { app: "y", name: "Blink", seconds: 5 }], claude: claude(412, 9) });
  expect(lines.map((l) => l.value)).toEqual(["6h 24m", "1", "412", "9 days"]);
  expect(JSON.stringify(lines)).not.toMatch(/Private|secret/);
});

it("has nothing to print when the day has barely started, or nothing is counted", () => {
  expect(ticketLines({ now, week: [{ day, seconds: 60 }], apps: [], claude: claude(0, 0) })).toEqual([]);
  expect(ticketLines({ now, week: [], apps: [], claude: null })).toEqual([]);
  // Yesterday's hours aren't today's.
  expect(ticketLines({ now, week: [{ day: "2026-12-27", seconds: 9000 }], apps: [], claude: null })).toEqual([]);
});

it("names the folder a ticket was really saved in", () => {
  expect(folderOf("C:\\Users\\you\\Pictures\\Aru day ticket.png")).toBe("Pictures");
  expect(folderOf("/home/you/Downloads/Aru day ticket.png")).toBe("Downloads");
});
