import { Notice } from "./controls";

type Source = { error: string | null; loading: boolean; reload: () => Promise<void> };

/** Retry failed local reads without triggering a provider sync or a write. */
export function Retry({ label, sources }: { label: string; sources: Source[] }) {
  const failed = sources.filter((source) => source.error);
  if (!failed.length) return null;
  return (
    <Notice>
      Couldn’t load {label}.{" "}
      <button className="btn sm" disabled={failed.some((s) => s.loading)} onClick={() => {
        for (const source of failed) void source.reload();
      }}>Retry</button>
    </Notice>
  );
}
