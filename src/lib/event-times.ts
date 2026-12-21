import { fromInputs } from "./myevents";

/** Seconds between an event's start and end; an end before the start is next day. */
export function eventLength(date: string, from: string, to: string): number {
  const start = fromInputs(date, from);
  const end = fromInputs(date, to);
  if (Number.isNaN(start) || Number.isNaN(end)) return NaN;
  const length = end - start;
  return length >= 0 ? length : length + 86_400;
}
