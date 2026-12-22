import { openUrl } from "@tauri-apps/plugin-opener";
import { Newspaper, Plus, RefreshCw, Trash2, Zap, Sparkles, MapPin } from "lucide-react";
import { useState } from "react";
import { api, errText } from "../../lib/api";
import { useAsync, useEvent, useNow } from "../../lib/hooks";
import { createStore } from "../../lib/store";
import { ago, newsView, storyTime, type NewsState, type NewsStory } from "../../lib/news";
import { Notice, Spinner, Switch } from "../../ui/controls";

/** News from sources the user added, and nothing else. Off until they
 *  turn it on; Aru never ships or suggests a source. */
export function NewsPanel() {
  const res = useAsync(() => api.news(), []);
  const [st, setSt] = useState<NewsState | null>(null);
  const [manage, setManage] = useState(false);
  const [busy, setBusy] = useState(false);
  const [err, setErr] = useState<string | null>(null);
  useEvent("news:changed", () => void api.news().then(setSt).catch((e) => setErr(errText(e))));
  const now = useNow(60_000) / 1000;
  const data = st ?? res.data;

  const run = (p: Promise<NewsState>) => {
    setBusy(true);
    setErr(null);
    return p
      .then((n) => {
        setSt(n);
        return true;
      })
      .catch((e) => {
        setErr(errText(e));
        return false;
      })
      .finally(() => setBusy(false));
  };

  if (!data) return res.error ? <Notice>{res.error} <button className="btn sm" disabled={res.loading} onClick={() => void res.reload()}>Retry</button></Notice> : <Spinner />;

  if (!data.on && !manage)
    return (
      <div className="news-intro">
        <Newspaper width={28} height={28} className="faint" />
        <h2 className="bay-h">News is off</h2>
        <p className="muted">
          Aru has no news sources of its own. If you want news here, you add the sites you trust (any site with an RSS or Atom feed), including your local paper. Aru checks them quietly every 15 minutes, pops up
          only breaking or genuinely cool stories, and leaves out anything that isn't family friendly.
        </p>
        <div className="row">
          <button
            className="btn primary"
            onClick={() =>
              void run(api.newsSetOn(true)).then((ok) => {
                if (ok && !data.sources.length) setManage(true);
              })
            }
          >
            Turn on News
          </button>
          {data.sources.length > 0 && <span className="faint">Your {data.sources.length === 1 ? "source is" : `${data.sources.length} sources are`} kept while it's off.</span>}
        </div>
        {err && <Notice>{err}</Notice>}
      </div>
    );

  if (manage || !data.sources.length) return <Sources st={data} busy={busy} err={err} run={run} onDone={data.sources.length ? () => setManage(false) : undefined} />;

  const v = newsView(data, now);
  const name = (url: string) => data.sources.find((s) => s.url === url)?.title ?? "";
  const failing = Object.keys(data.errors).filter((u) => data.sources.some((s) => s.url === u)).length;
  return (
    <div className="news">
      <div className="row news-head">
        <span className="faint grow">
          {data.checked_at ? `Checked ${ago(data.checked_at, now)}` : "Checks every 15 minutes"}
          {failing ? ` · ${failing} source${failing === 1 ? "" : "s"} not loading` : ""}
        </span>
        <button className="btn sm ghost" disabled={busy} onClick={() => void run(api.newsRefresh())} aria-label="Check sources now">
          {busy ? <Spinner size={12} /> : <RefreshCw />} Refresh
        </button>
        <button className="btn sm" onClick={() => setManage(true)}>
          Sources
        </button>
      </div>
      {err && <Notice>{err}</Notice>}
      <div className="news-cols">
        <section>
          <h2 className="bay-h">Worth a look</h2>
          {v.worth.length ? <Stories list={v.worth} now={now} name={name} /> : <p className="faint">Nothing breaking or new and exciting in the last day.</p>}
        </section>
        <section>
          <h2 className="bay-h">{v.restTitle}</h2>
          {v.rest.length ? (
            <Stories list={v.rest} now={now} name={name} />
          ) : (
            <p className="faint">{v.restTitle === "Local" ? "No local stories yet." : "No stories yet."}</p>
          )}
          {v.restTitle !== "Local" && <p className="faint news-tip">Mark a source as local in Sources to see your local news here.</p>}
        </section>
      </div>
    </div>
  );
}

/** Stories opened since Aru started, shown dimmed. */
const opened = createStore<ReadonlySet<string>>(new Set());

function Stories({ list, now, name }: { list: NewsStory[]; now: number; name: (url: string) => string }) {
  const [failed, setFailed] = useState<string | null>(null);
  const seen = opened.use();
  const open = (s: NewsStory) => {
    if (!s.link) return;
    setFailed(null);
    void openUrl(s.link)
      .then(() => opened.set((o) => new Set(o).add(s.id)))
      .catch(() => setFailed(s.link!));
  };
  return (
    <ul className="list news-list">
      {list.map((s) => {
        const Icon = s.kind === "breaking" ? Zap : s.kind === "cool" ? Sparkles : null;
        return (
          <li key={s.id}>
            <button className={`news-story ${seen.has(s.id) ? "seen" : ""}`} disabled={!s.link} title={s.link} onClick={() => open(s)}>
              <span className="news-title">
                {Icon && <Icon width={12} height={12} className="amber" aria-label={s.kind === "breaking" ? "Breaking" : "Cool"} />} {s.title}
              </span>
              <span className="faint truncate">
                {name(s.source)} · {ago(storyTime(s), now)}
              </span>
            </button>
            {failed === s.link && !!failed && <p role="alert">Couldn’t open the article. Check your default browser.</p>}
          </li>
        );
      })}
    </ul>
  );
}

function Sources({ st, busy, err, run, onDone }: { st: NewsState; busy: boolean; err: string | null; run: (p: Promise<NewsState>) => Promise<boolean>; onDone?: () => void }) {
  const [url, setUrl] = useState("");
  const [local, setLocal] = useState(false);
  return (
    <div className="news-sources">
      <div className="row">
        <h2 className="bay-h grow">Your news sources</h2>
        <span className="faint">News</span>
        <Switch on={st.on} onChange={(on) => void run(api.newsSetOn(on))} label="News on" />
        {onDone && (
          <button className="btn sm" onClick={onDone}>
            Done
          </button>
        )}
      </div>
      <form
        className="row"
        onSubmit={(e) => {
          e.preventDefault();
          if (!url.trim() || busy) return;
          void run(api.newsAddSource(url.trim(), local)).then((ok) => {
            if (ok) {
              setUrl("");
              setLocal(false);
            }
          });
        }}
      >
        <input className="field grow" placeholder="A news site or its RSS feed, e.g. yourtownpaper.com/rss" value={url} onChange={(e) => setUrl(e.target.value)} aria-label="News site or feed address" autoFocus />
        <label className="row news-local">
          <input type="checkbox" checked={local} onChange={(e) => setLocal(e.target.checked)} /> Local news
        </label>
        <button className="btn primary" disabled={!url.trim() || busy}>
          {busy ? <Spinner size={12} /> : <Plus />} Add
        </button>
      </form>
      {err && <Notice>{err}</Notice>}
      {st.sources.length ? (
        <ul className="list">
          {st.sources.map((s) => (
            <li key={s.url} className="row news-src">
              <div className="grow news-src-name">
                <span className="truncate">{s.title}</span>
                <span className={`truncate ${st.errors[s.url] ? "news-err" : "faint"}`}>{st.errors[s.url] ?? s.url}</span>
              </div>
              <button className={`btn sm ${s.local ? "" : "ghost"}`} aria-pressed={s.local} onClick={() => void run(api.newsSetLocal(s.url, !s.local))} title="Local stories show when nothing is breaking">
                <MapPin /> Local
              </button>
              <button className="btn sm ghost" onClick={() => void run(api.newsRemoveSource(s.url))} aria-label={`Remove ${s.title}`}>
                <Trash2 />
              </button>
            </li>
          ))}
        </ul>
      ) : (
        <p className="faint">
          Add the sites you want news from. Aru doesn't come with any and won't pick any for you. Most news sites have a feed: paste the site's address and Aru finds it, or paste the RSS link itself.
        </p>
      )}
    </div>
  );
}
