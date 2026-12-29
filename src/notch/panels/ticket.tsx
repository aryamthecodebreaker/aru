import { useEffect, useMemo, useRef, useState } from "react";
import { api, errText } from "../../lib/api";
import { isoDay } from "../../lib/format";
import { useAsync, useNow, useSettings } from "../../lib/hooks";
import { FILE_MANAGER } from "../../lib/platform";
import { drawTicket, folderOf, TICKET_H, TICKET_W, ticketLines } from "../../lib/ticket";
import { Notice } from "../../ui/controls";
import { FolderOpen, Save } from "../../ui/icons";
import { bodyOf, DOT_KEY, dotLook } from "../dotlook";

/** Today as a train ticket: a picture to save and share. */
export function TicketPanel() {
  const now = useNow(60_000);
  return <Ticket key={isoDay(now)} now={now} />;
}

function Ticket({ now }: { now: number }) {
  const { s } = useSettings();
  const pet = s[DOT_KEY];
  const today = isoDay(now);
  // A tracker that's switched off isn't an error here: its lines stay off.
  const read = useAsync(async () => {
    const [week, apps, claude] = await Promise.all([api.screentimeWeek(today).catch(() => []), api.screentimeDay(today).catch(() => []), api.claudeStats().catch(() => null)]);
    return { week, apps, claude };
    // Again every minute, so a ticket left open, and the picture it saves, keep up.
  }, [now]);
  const lines = useMemo(() => (read.data ? ticketLines({ now, ...read.data }) : []), [read.data, now]);
  const canvas = useRef<HTMLCanvasElement>(null);
  const [saved, setSaved] = useState<string | null>(null);
  const [busy, setBusy] = useState(false);
  const [err, setErr] = useState<string | null>(null);

  useEffect(() => {
    let gone = false;
    const font = getComputedStyle(document.body).fontFamily;
    const draw = () => {
      const ctx = canvas.current?.getContext("2d");
      if (!gone && ctx && read.data) drawTicket(ctx, lines, now, read.data.week, bodyOf(dotLook(pet)).stand, font);
    };
    draw();
    // The first drawing can come before the letters have loaded.
    void document.fonts?.ready.then(draw);
    return () => void (gone = true);
  }, [lines, read.data, now, pet]);

  if (read.data && !lines.length)
    return <Notice info>Nothing to print yet. Your ticket fills in as you use your computer today, from Screen time and Claude Code.</Notice>;
  const save = async () => {
    setBusy(true);
    setErr(null);
    try {
      setSaved(await api.ticketSave(canvas.current!.toDataURL("image/png").split(",")[1], today));
    } catch (e) {
      setErr(errText(e));
    }
    setBusy(false);
  };
  return (
    <div className="tkt">
      <canvas ref={canvas} width={TICKET_W} height={TICKET_H} role="img" aria-label={`Today's ticket. ${lines.map((l) => `${l.label}: ${l.value}`).join(". ")}`} />
      <div className="row">
        <button className="btn primary" disabled={!read.data || busy} onClick={() => void save()}>
          <Save aria-hidden /> Save picture
        </button>
        {saved && (
          <button className="btn ghost" onClick={() => void api.showInFolder(saved).catch((e) => setErr(errText(e)))}>
            <FolderOpen aria-hidden /> Show in {FILE_MANAGER}
          </button>
        )}
        <span className="faint grow" role="status">
          {err ?? (saved ? `Saved in ${folderOf(saved)}` : "Only counts, no names. It stays on your computer until you share it.")}
        </span>
      </div>
    </div>
  );
}
