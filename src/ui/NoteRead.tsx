import { useMemo, useState, type HTMLAttributes } from "react";
import { notePreview } from "../lib/note";

type Images = [shown: boolean, show: (on: boolean) => void];

/** `images`: where to keep the choice, when it must outlast this view. */
export function NoteRead({ text, tasks = false, images, ...props }: HTMLAttributes<HTMLDivElement> & { text: string; tasks?: boolean; images?: Images }) {
  const own = useState(false);
  const [shown, setShown] = images ?? own;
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
