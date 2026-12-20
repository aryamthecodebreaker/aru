import { createStore } from "./store";

type Draft = { text: string; status: "saving" | "failed" | "oversize" };

// Keep one draft per editor across panel switches. A clean editor reads from
// settings directly, so opening a panel before settings load never writes "".
export function createTextSave(delay: number, persist: (text: string) => Promise<void>) {
  const draft = createStore<Draft | null>(null);
  let timer: ReturnType<typeof setTimeout> | undefined;
  let writing = false;

  function edit(text: string) {
    clearTimeout(timer);
    // settings_set checks Rust String::len() in UTF-8 bytes.
    if (text.length > 20_000 || new TextEncoder().encode(text).length > 20_000) {
      timer = undefined;
      draft.set({ text, status: "oversize" });
      return;
    }
    draft.set({ text, status: "saving" });
    timer = setTimeout(flush, delay);
  }

  async function flush() {
    clearTimeout(timer);
    timer = undefined;
    const current = draft.get();
    if (!current || current.status === "oversize" || writing) return;
    writing = true;
    const pending: Draft = current.status === "failed" ? { ...current, status: "saving" } : current;
    if (pending !== current) draft.set(pending);
    try {
      await persist(pending.text);
      if (draft.get() === pending) draft.set(null);
    } catch {
      if (draft.get() === pending) draft.set({ ...pending, status: "failed" });
    } finally {
      writing = false;
      // A newer edit may have reached its deadline while this write was busy.
      if (timer === undefined && draft.get()?.status === "saving") void flush();
    }
  }

  function leave() {
    if (timer !== undefined) void flush();
  }

  return { draft, edit, flush, leave };
}
