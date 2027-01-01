import { useEffect, useRef, useState } from "react";
import { errText } from "../../lib/api";
import { Notice } from "../../ui/controls";
import type { PanelProps } from "../panels";
import { onNotch, type ToolCtx } from "./types";

/** What a tool gets, and the line its messages show in: in the panel while
 *  that's open, otherwise on the notch itself. */
export function useToolCtx(props: PanelProps) {
  const [msg, setMsg] = useState<{ title: string; body?: string; err?: boolean } | null>(null);
  const here = useRef(false);
  useEffect(() => {
    here.current = true;
    return () => void (here.current = false);
  }, []);
  // Good news leaves by itself; errors stay until the next action.
  useEffect(() => {
    if (!msg || msg.err) return;
    const t = window.setTimeout(() => setMsg(null), 5000);
    return () => window.clearTimeout(t);
  }, [msg]);
  const ctx: ToolCtx = {
    ...props,
    flash: (title, body) => (here.current ? setMsg({ title, body }) : onNotch.say?.(title, body)),
    fail: (e) => (here.current ? setMsg({ title: errText(e), err: true }) : onNotch.say?.(errText(e))),
  };
  const notice = msg && <Notice info={!msg.err}>{msg.body ? `${msg.title}. ${msg.body}` : msg.title}</Notice>;
  return { ctx, notice, clear: () => setMsg(null) };
}
