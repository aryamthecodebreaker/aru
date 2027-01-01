// Stands in for github.com: the newest release is the test build in DIR.
import { createServer } from "node:https";
import { readFileSync, existsSync, appendFileSync } from "node:fs";
import { join, basename } from "node:path";
const [dir, cert, key, log] = process.argv.slice(2);
const V = JSON.parse(readFileSync(join(dir, "latest.json"))).version;
createServer({ cert: readFileSync(cert), key: readFileSync(key) }, (q, r) => {
  appendFileSync(log, `${q.headers.host} ${q.url}\n`);
  if (q.headers.host.startsWith("api.")) return r.writeHead(200, { "content-type": "application/json" }).end(JSON.stringify({ tag_name: `v${V}`, draft: false, prerelease: false, html_url: "https://github.com/x", assets: [] }));
  const f = join(dir, basename(q.url.split("?")[0]));
  if (!q.url.includes("/releases/") || !existsSync(f)) return r.writeHead(404).end();
  r.writeHead(200, { "content-type": "application/octet-stream" }).end(readFileSync(f));
}).listen(443, "127.0.0.1");
