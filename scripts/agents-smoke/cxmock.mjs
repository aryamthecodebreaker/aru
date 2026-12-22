import http from "node:http";
http.createServer((q, s) => {
  let b = ""; q.on("data", (d) => (b += d)); q.on("end", () => {
    if (q.method === "GET") return s.setHeader("content-type", "application/json"), s.end('{"models":[]}');
    const ev = [{ type: "response.created", response: { id: "r1" } }, { type: "response.output_item.done", output_index: 0, item: { type: "message", id: "m1", role: "assistant", content: [{ type: "output_text", text: "DONE" }] } }, { type: "response.completed", response: { id: "r1", usage: { input_tokens: 1, output_tokens: 1, total_tokens: 2 } } }];
    s.setHeader("content-type", "text/event-stream"); s.end(ev.map((e) => `event: ${e.type}\ndata: ${JSON.stringify(e)}\n\n`).join(""));
  });
}).listen(8098, "127.0.0.1");
