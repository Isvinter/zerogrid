// What the page says about the live positions of others: how old one is, when
// it counts as an old one, and on which side of its dot a label stands. Pure
// and without the DOM. Trail says the same with the same limits (`LiveTexts.swift`).

// No run-time imports, so `node --test` can load it.

import type { AttachmentView, MessageView } from "./api";

const MINUTE_MS = 60_000;
/** From this age on a position is shown as an old one. */
const STALE_MINUTES = 5;

/** Whole minutes since `atMs`. */
function minutesSince(atMs: number, now: number): number {
  return Math.floor((now - atMs) / MINUTE_MS);
}

/** "gerade eben", "vor 4 min", "vor 1 h 5 min"; one from the future (the clock was set) is new. */
export function ageText(atMs: number, now: number): string {
  const minutes = minutesSince(atMs, now);
  if (minutes < 1) return "gerade eben";
  if (minutes < 60) return `vor ${minutes} min`;
  const rest = minutes % 60;
  const hours = `vor ${Math.floor(minutes / 60)} h`;
  return rest === 0 ? hours : `${hours} ${rest} min`;
}

export function stale(atMs: number, now: number): boolean {
  return minutesSince(atMs, now) >= STALE_MINUTES;
}

type LiveView = Extract<AttachmentView, { kind: "live" }>;

/** The message in the conversation that began what the other one still sends at `now`; `null` for none. */
export function runningBegin(thread: Pick<MessageView, "from_me" | "attachment">[], now: number): LiveView | null {
  for (const { from_me, attachment } of thread) {
    if (from_me || attachment?.kind !== "live" || !attachment.begins || !attachment.running) continue;
    // `running` is as old as the conversation was read.
    if (attachment.until_ms === null || attachment.until_ms > now) return attachment;
  }
  return null;
}

/** A dot on the map in pixels, and how wide its label is. */
export interface Mark {
  x: number;
  y: number;
  width: number;
}

/** Half of a dot, and from its middle to the lower edge of the label below it, in pixels; see `.live-dot` in style.css. */
const DOT_RADIUS_PX = 15;
const LABEL_END_PX = 39;
const LABEL_HEIGHT_PX = 20;

/**
 * Whether the label of each dot stands above it instead of below: for the
 * northern one of two whose signs would cover each other.
 */
export function labelsAbove(marks: Mark[]): boolean[] {
  return marks.map((mark, i) =>
    marks.some((other, j) => {
      const below = other.y - mark.y;
      if (i === j || below < 0 || (below === 0 && j < i)) return false;
      const beside = Math.abs(other.x - mark.x);
      const onDot = below < LABEL_END_PX + DOT_RADIUS_PX && beside < mark.width / 2 + DOT_RADIUS_PX;
      const onLabel = below < LABEL_HEIGHT_PX && beside < (mark.width + other.width) / 2;
      return onDot || onLabel;
    }),
  );
}
