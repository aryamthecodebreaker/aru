import { expect, it } from "vitest";
import type { Agent } from "../../lib/api";
import { answerOf, byUrgency, doing, pickChoice, projectName, showLabel } from "./agents";

it("puts who needs you first, then working, and holds rows still within a state", () => {
  const agent = (id: string, state: Agent["state"], since: number) => ({ id, state, since }) as Agent;
  const list = [agent("older", "done", 1), agent("done", "done", 5), agent("new", "working", 20), agent("old", "working", 10), agent("ask", "waiting", 30)];
  const order = ["ask", "old", "new", "done", "older"];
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

it("names what a session was asked only when two could be mixed up", () => {
  const agent = (id: string, project: string, prompt: string) => ({ id, project, prompt, tool: "claude", place: "terminal" }) as Agent;
  const [a, b, c] = [agent("1", "aru", "Fix the tests"), agent("2", "aru", "Write docs"), agent("3", "website", "Ship it")];
  expect(showLabel(a, [a, b, c])).toBe("Show terminal for aru: Fix the tests");
  expect(showLabel(c, [a, b, c])).toBe("Show terminal for website");
});

it("adds the folder above only when two projects share a name", () => {
  const agent = (project: string, cwd: string) => ({ project, cwd }) as Agent;
  const [a, b] = [agent("api", "C:\\work\\client-a\\api"), agent("api", "C:\\work\\client-b\\api")];
  expect(projectName(a, [a, b])).toBe("client-a/api");
  expect(projectName(b, [a, b])).toBe("client-b/api");
  // Two sessions in one project aren't two projects, however the path is written.
  expect(projectName(a, [a, agent("api", "c:/work/client-a/api/")])).toBe("api");
  const deep = [agent("api", "/one/app/api"), agent("api", "/two/app/api")];
  expect(deep.map((x) => projectName(x, deep))).toEqual(["/one/app/api", "/two/app/api"]);
  const bare = [agent("api", ""), a];
  expect(bare.map((x) => projectName(x, bare))).toEqual(["api", "client-a/api"]);
});

it("says what a session does in words, whatever is known of it", () => {
  const agent = (over: Partial<Agent>) => ({ note: null, prompt: null, ...over }) as Agent;
  expect(doing(agent({ state: "waiting", note: "Needs your permission", prompt: "Ship it" }))).toBe("Needs your permission");
  expect(doing(agent({ state: "working", prompt: "Ship it" }))).toBe("Ship it");
  expect(doing(agent({ state: "ready", prompt: "Ship it" }))).toBe("Waiting for your next message");
  expect(doing(agent({ state: "done" }))).toBe("Finished its turn");
});
