import { useMemo, useState, type HTMLAttributes } from "react";
import { notePreview } from "../lib/note";

export function NoteRead({ text, tasks = false, ...props }: HTMLAttributes<HTMLDivElement> & { text: string; tasks?: boolean }) {
  const [shown, setShown] = useState(false);
  const { html, hidden } = useMemo(() => notePreview(text, tasks, shown), [text, tasks, shown]);
  return (
    <>
      {hidden && (
        <div className="img-bar">
          <span className="grow">Images hidden to stop tracking.</span>
          <button className="btn sm" onClick={() => setShown(true)}>Show images</button>
        </div>
      )}
      <div {...props} dangerouslySetInnerHTML={{ __html: html }} />
    </>
  );
}
