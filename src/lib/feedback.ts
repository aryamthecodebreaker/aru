/** "Something wrong? Tell us" in Settings. Aru sends nothing: it opens a page in
 *  the browser with the words filled in, and the person sends it there. */
import { REPO_URL } from "./star";

/** The Google Form the words go into: its link up to /viewform, and the
 *  id of its question. It needs no account. */
export const FORM = {
  url: "https://docs.google.com/forms/d/e/1FAIpQLSfH5TS6xwER8_-HI25OJ2DteHnmN9MFGG4BYM93WolO5UjQUQ/viewform",
  words: "entry.967452307",
};

/** Longer links than this don't open everywhere on Windows. */
const LINK_MAX = 2000;

/** "Aru 0.3.48 on Windows": all that is added to what they wrote. */
export const aboutLine = (version: string | undefined, os: string) => `Aru${version ? ` ${version}` : ""} on ${os}`;

/** `left` is true when the words don't fit in the link, so they have to be pasted. */
export type FeedbackLink = { url: string; left: boolean };

function link(base: string, words: [id: string, text: string], rest: Record<string, string>): FeedbackLink {
  const full = `${base}?${new URLSearchParams({ ...rest, [words[0]]: words[1] })}`;
  if (full.length <= LINK_MAX) return { url: full, left: false };
  return { url: `${base}?${new URLSearchParams(rest)}`, left: true };
}

/** What goes into the form's one box. */
export const withAbout = (text: string, about: string) => `${text}\n\n(${about})`;

export const formLink = (text: string, about: string, form = FORM) =>
  link(form.url, [form.words, withAbout(text, about)], { usp: "pp_url" });

/** The bug report on GitHub (.github/ISSUE_TEMPLATE/bug_report.yml), by its field ids. */
export const githubLink = (text: string, version: string | undefined, os: string) =>
  link(`${REPO_URL}/issues/new`, ["what", text], { template: "bug_report.yml", system: os, ...(version ? { version } : {}) });
