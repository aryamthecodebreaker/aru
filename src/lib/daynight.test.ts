import { expect, it } from "vitest";
import { lightParts, minutesOf, nextSwitch } from "./daynight";

it("finds the next switch, also past midnight", () => {
  expect(nextSwitch("19:00", "07:00", minutesOf("14:05"))).toEqual({ to: "dark", mins: 295 });
  expect(nextSwitch("19:00", "07:00", minutesOf("23:00"))).toEqual({ to: "light", mins: 480 });
  // At the moment of a switch, the other one is next.
  expect(nextSwitch("19:00", "07:00", minutesOf("19:00"))).toEqual({ to: "light", mins: 720 });
  expect(nextSwitch("08:00", "08:00", 0)).toBeNull();
});

it("draws the light hours in one piece, or two around midnight", () => {
  expect(lightParts("18:00", "06:00")).toEqual([{ left: 25, width: 50 }]);
  expect(lightParts("06:00", "18:00")).toEqual([
    { left: 0, width: 25 },
    { left: 75, width: 25 },
  ]);
});
