import { expect, it } from "vitest";
import type { Agent } from "../../lib/api";
import { byUrgency } from "./agents";

it("puts who needs you first, then working, and holds rows still within a state", () => {
  const agent = (id: string, state: Agent["state"], since: number) => ({ id, state, since }) as Agent;
  const list = [agent("done", "done", 1), agent("new", "working", 20), agent("old", "working", 10), agent("ask", "waiting", 30)];
  const order = ["ask", "old", "new", "done"];
  expect(byUrgency(list).map((a) => a.id)).toEqual(order);
  expect(byUrgency([...list].reverse()).map((a) => a.id)).toEqual(order);
});
