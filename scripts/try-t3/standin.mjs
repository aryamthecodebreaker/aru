// A stand-in for Anthropic's server: what the last typed message says decides.
import http from "node:http";
const Q = { questions: [{ question: "Which colour?", header: "Colour", multiSelect: false, options: [{ label: "Amber", description: "warm" }, { label: "Blue", description: "cold" }] }] };
const PLANS = [["Add a file", "Bash", { command: "touch by-t3.txt", description: "Add a file" }], ["Pick one for me", "AskUserQuestion", Q], ["In the garden", "Bash", { command: "touch here.txt", description: "Garden" }], ["Ask me first", "Bash", { command: "touch asked.txt", description: "Ask first" }]];
http.createServer((q, s) => {
  let b = "";
  q.on("data", (d) => (b += d));
  q.on("end", () => {
    if (q.method !== "POST" || q.url.includes("count_tokens")) return s.setHeader("content-type", "application/json").end('{"input_tokens":1}');
    const body = JSON.parse(b), said = JSON.stringify(body.messages);
    const plan = body.tools?.length && !said.includes('"tool_result"') && PLANS.find(([w]) => said.includes(w));
    const [block, delta] = plan ? [{ type: "tool_use", id: `toolu_${Date.now()}`, name: plan[1], input: {} }, { type: "input_json_delta", partial_json: JSON.stringify(plan[2]) }] : [{ type: "text", text: "" }, { type: "text_delta", text: "All sorted" }];
    const message = { id: `msg_${Date.now()}`, type: "message", role: "assistant", model: body.model, content: [], stop_reason: null, stop_sequence: null, usage: { input_tokens: 1, output_tokens: 1 } };
    s.setHeader("content-type", "text/event-stream");
    for (const e of [{ type: "message_start", message }, { type: "content_block_start", index: 0, content_block: block }, { type: "content_block_delta", index: 0, delta }, { type: "content_block_stop", index: 0 }, { type: "message_delta", delta: { stop_reason: plan ? "tool_use" : "end_turn", stop_sequence: null }, usage: { output_tokens: 1 } }, { type: "message_stop" }]) s.write(`event: ${e.type}\ndata: ${JSON.stringify(e)}\n\n`);
    s.end();
  });
}).listen(8097, "127.0.0.1");
