// Added by Aru when you turned on "Approve OpenCode from the notch", and
// removed when you turn that off. It tells Aru, on this computer only, when
// OpenCode asks for permission or has a question, and passes on Allow or Deny.
// When Aru isn't running it does nothing. https://github.com/aryamthecodebreaker/aru
import { readFileSync } from "node:fs"
import { connect } from "node:net"

const TOKEN_FILE = "ARU_TOKEN_FILE"
const PORT = "ARU_PORT"

/** Send Aru an event. `answer` gets its reply, and says whether OpenCode took it. */
function tell(event, headers, answer) {
  let token
  try {
    token = readFileSync(TOKEN_FILE, "utf8").trim()
  } catch {
    return () => {}
  }
  const body = Buffer.from(JSON.stringify(event))
  const head = ["POST /opencode HTTP/1.1", "Host: 127.0.0.1", "Content-Type: application/json", `X-Aru-Token: ${token}`, ...headers, `Content-Length: ${body.length}`, "Connection: close"]
  const line = connect(PORT, "127.0.0.1", () => line.write(Buffer.concat([Buffer.from(head.join("\r\n") + "\r\n\r\n"), body])))
  let got = ""
  let read = false
  line.on("error", () => {})
  line.on("data", async (chunk) => {
    got += chunk
    const end = got.indexOf("\r\n\r\n")
    if (read || end < 0) return
    const size = Number(/content-length: *(\d+)/i.exec(got.slice(0, end))?.[1] ?? 0)
    const text = got.slice(end + 4)
    if (text.length < size) return
    read = true
    try {
      if (answer && size > 0 && (await answer(JSON.parse(text)))) line.write("ack")
    } catch {}
    line.end()
  })
  line.unref()
  return () => line.destroy()
}

/** A map that forgets its oldest entries. */
function keep(map, key, value) {
  map.set(key, value)
  if (map.size > 500) map.delete(map.keys().next().value)
}

/** What both versions share. `reply(request, "once" | "reject")` answers OpenCode. */
function watch(cwd, headers, reply) {
  const calls = new Map()
  const parents = new Map()
  const waiting = new Map()
  const early = new Map()
  const main = (id) => {
    for (let n = 0; parents.has(id) && n < 20; n++) id = parents.get(id)
    return id
  }
  const about = (id) => ({ session_id: main(id), agent_id: main(id) === id ? "" : id, cwd })
  return {
    session: (id, parent) => parent && keep(parents, id, parent),
    /** A tool call, whose name and input can come one after the other. */
    call(id, known) {
      keep(calls, id, { ...calls.get(id), ...known })
      if (known.input) early.get(id)?.()
    },
    asked(request, action, resources, call) {
      let timer
      const send = () => {
        clearTimeout(timer)
        early.delete(call)
        const event = { hook_event_name: "PermissionRequest", ...about(request.sessionID), action, resources, ...calls.get(call) }
        const stop = tell(event, headers, async (answer) => {
          // Answered in OpenCode in the meantime.
          if (!waiting.delete(request.id)) return false
          return await reply(request, answer.reply)
        })
        keep(waiting, request.id, stop)
      }
      if (!call || calls.get(call)?.input) return send()
      // The request often comes a moment before the news of its tool call.
      timer = setTimeout(send, 500)
      early.set(call, send)
      keep(waiting, request.id, () => {
        clearTimeout(timer)
        early.delete(call)
      })
    },
    question: (session, message) => tell({ hook_event_name: "Notification", notification_type: "elicitation_dialog", ...about(session), message }, headers),
    /** Answered in OpenCode: Aru can stop asking. */
    settled(session, request) {
      waiting.get(request)?.()
      waiting.delete(request)
      tell({ hook_event_name: "PostToolUse", ...about(session) }, headers)
    },
  }
}

/** OpenCode 1. */
async function first({ client, directory }) {
  const aru = watch(directory, [`X-Aru-Pid: ${process.pid}`], async (request, response) => {
    const done = await client.postSessionIdPermissionsPermissionId({ path: { id: request.sessionID, permissionID: request.id }, body: { response } })
    return !done.error
  })
  return {
    event: async ({ event: { type, properties: p } }) => {
      if (type === "session.created") aru.session(p.info.id, p.info.parentID)
      else if (type === "message.part.updated" && p.part.type === "tool" && p.part.state.status === "running") aru.call(p.part.callID, { tool: p.part.tool, input: p.part.state.input })
      else if (type === "permission.asked") aru.asked(p, p.permission, p.patterns, p.tool?.callID)
      else if (type === "permission.replied") aru.settled(p.sessionID, p.requestID)
      else if (type === "question.asked") aru.question(p.sessionID, p.questions[0]?.question)
      else if (type === "question.replied" || type === "question.rejected") aru.settled(p.sessionID)
    },
  }
}

/** OpenCode 2. One background service runs every session, once per folder. */
const second = {
  id: "aru",
  setup(ctx) {
    const here = ctx.location.directory
    const aru = watch(here, [`X-Aru-Pid: ${process.pid}`, "X-Aru-Entry: service"], async (request, reply) => {
      // 2.0 calls the answer "reply", later versions "decision".
      await ctx.permission.reply({ sessionID: request.sessionID, requestID: request.id, reply, decision: reply })
      return true
    })
    const events = ctx.event.subscribe()[Symbol.asyncIterator]()
    void (async () => {
      for (let next = await events.next(); !next.done; next = await events.next()) {
        const { type, data: d, location } = next.value
        if (location && location.directory !== here) continue
        try {
          if (type === "session.created") aru.session(d.sessionID, d.parentID)
          else if (type === "session.tool.called") aru.call(d.id, { input: d.input })
          else if (type === "session.tool.input.started") aru.call(d.id, { tool: d.name })
          else if (type === "permission.asked") aru.asked(d, d.action, d.resources, d.source?.id)
          else if (type === "permission.replied") aru.settled(d.sessionID, d.requestID)
          else if (type === "form.created") aru.question(d.form.sessionID, d.form.fields[0]?.description ?? d.form.fields[0]?.title ?? d.form.title)
          else if (type === "form.replied" || type === "form.cancelled") aru.settled(d.sessionID)
        } catch {}
      }
    })().catch(() => {})
    return () => void events.return?.()
  },
}

// Version 2 wants an object and gives plugins this module; version 1 wants a
// function, and older ones don't start when they get anything else.
const two = await import("@opencode/plugin").then(
  () => true,
  () => false,
)
export default two ? second : first
