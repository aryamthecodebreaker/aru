import { expect, it } from "vitest";
import type { Agent } from "../../lib/api";
import { answerOf, byUrgency, pickChoice } from "./agents";

it("puts who needs you first, then working, and holds rows still within a state", () => {
  const agent = (id: string, state: Agent["state"], since: number) => ({ id, state, since }) as Agent;
  const list = [agent("done", "done", 1), agent("new", "working", 20), agent("old", "working", 10), agent("ask", "waiting", 30)];
  const order = ["ask", "old", "new", "done"];
  expect(byUrgency(list).map((a) => a.id)).toEqual(order);
  expect(byUrgency([...list].reverse()).map((a) => a.id)).toEqual(order);
});

it("keeps one answer where one is allowed, and several where they fit", () => {
  const empty = { picked: [], own: "" };
  const one = pickChoice({ picked: ["A"], own: "mine" }, "B", false);
  expect(answerOf(one)).toEqual(["B"]);
  expect(answerOf(pickChoice(one, "B", false))).toEqual([]);
  const two = pickChoice(pickChoice(empty, "A", true), "B", true);
  expect(answerOf({ ...two, own: " and C " })).toEqual(["A", "B", "and C"]);
  expect(answerOf(pickChoice(two, "A", true))).toEqual(["B"]);
});
