// The page logic of the messages area: grouping by day, previews, counters and
// the rule for sending. Pure and without the DOM.

// No run-time imports, so `node --test` can load it. The few words come in as
// `Words` (the page fills them from `messages.today`, `messages.yesterday` and
// `messages.you`), like the locale of the date.

import type { AttachmentFile, AttachmentView, ChatSummary, Contact, MessageView, PreviewKind } from "./api";

/** Words and locale the page passes in. */
export interface Words {
  today: string;
  yesterday: string;
  /** Put before the preview of one's own last message, e.g. "Du: ". */
  you: string;
  /** BCP 47 code of the shown language, for dates and numbers. */
  locale: string;
  /** What a message without text carries, e.g. "📷 Bild". */
  attachments: Record<PreviewKind, string>;
  photos: Counted;
  notes: Counted;
  /** The line of a voice call; `done` has `{duration}` for how long it was. */
  calls: Record<"plain" | "done" | "unanswered" | "missed" | "declinedOwn" | "declined" | "failed", string>;
}

/** A thing to be counted, e.g. "Foto" and "Fotos". */
export interface Counted {
  one: string;
  other: string;
}

const PREVIEW_MAX = 60;
const TEXT_MAX = 4000;
const IMAGE_MAX_PX = 320;
/** Narrower than this a picture can hardly be hit. */
const IMAGE_MIN_WIDTH_PX = 48;

/** "Heute", "Gestern" by local calendar day, else the date (as `format.ts` shows dates: medium). */
export function dayLabel(ms: number, now: number, words: Words): string {
  const date = new Date(ms);
  const today = new Date(now);
  const day = (d: Date) => new Date(d.getFullYear(), d.getMonth(), d.getDate()).getTime();
  if (day(date) === day(today)) return words.today;
  const yesterday = new Date(today.getFullYear(), today.getMonth(), today.getDate() - 1).getTime();
  if (day(date) === yesterday) return words.yesterday;
  return date.toLocaleDateString(words.locale, { dateStyle: "medium" });
}

/** Neighbouring messages of one day together; the order of the input stays. */
export function groupByDay(
  messages: MessageView[],
  now: number,
  words: Words,
): { label: string; messages: MessageView[] }[] {
  const groups: { label: string; messages: MessageView[] }[] = [];
  for (const message of messages) {
    const label = dayLabel(message.sent_at_ms, now, words);
    const last = groups[groups.length - 1];
    if (last && last.label === label) last.messages.push(message);
    else groups.push({ label, messages: [message] });
  }
  return groups;
}

/** What a conversation ends with if its last message has no text. */
function attachmentWord(kind: string | null | undefined, words: Words): string {
  if (!kind) return "";
  const known = Object.hasOwn(words.attachments, kind) ? (kind as PreviewKind) : "unknown";
  return words.attachments[known];
}

/**
 * First line of the last text, cut at 60 characters (Unicode scalars) with "…", without a text what the message
 * carries; "Du: " before one's own.
 */
export function preview(chat: ChatSummary, words: Words): string {
  const line = chat.last_text.split(/\r\n|\r|\n/)[0] ?? "";
  const scalars = Array.from(line);
  const cut = scalars.length > PREVIEW_MAX ? scalars.slice(0, PREVIEW_MAX).join("") + "…" : line;
  // Only the one called has missed a call.
  const kind = chat.last_from_me && chat.last_attachment === "call_missed" ? "call" : chat.last_attachment;
  const shown = chat.last_text === "" ? attachmentWord(kind, words) : cut;
  return chat.last_from_me ? words.you + shown : shown;
}

/** How long a call was: "4:32 min", from an hour on "1:02:05 h". */
function callDuration(seconds: number): string {
  const two = (value: number) => String(value).padStart(2, "0");
  const hours = Math.floor(seconds / 3600);
  const minutes = Math.floor(seconds / 60) % 60;
  return hours > 0 ? `${hours}:${two(minutes)}:${two(seconds % 60)} h` : `${minutes}:${two(seconds % 60)} min`;
}

/** What the line of a voice call says, seen by the caller (`fromMe`) or the one called. */
export function callLine(view: Extract<AttachmentView, { kind: "call" }>, fromMe: boolean, words: Words): string {
  const { calls } = words;
  switch (view.outcome) {
    case "answered":
      return view.duration_s === null ? calls.plain : calls.done.replace("{duration}", callDuration(view.duration_s));
    case "no_answer":
    case "cancelled":
    case "busy":
      return fromMe ? calls.unanswered : calls.missed;
    case "declined":
      return fromMe ? calls.declinedOwn : calls.declined;
    case "failed":
      return calls.failed;
    default:
      return calls.plain;
  }
}

/** Counter of unread messages: nothing for 0, the number up to 99, then "99+". */
export function badge(unread: number): string {
  if (unread <= 0) return "";
  return unread > 99 ? "99+" : String(unread);
}

/** The rule of `chat::message_text_ok`: 1 to 4000 Unicode scalars after `trim`, with an attachment also none. */
export function canSend(text: string, hasAttachment = false): boolean {
  const length = Array.from(text.trim()).length;
  return (length >= 1 || hasAttachment) && length <= TEXT_MAX;
}

/** A number with its unit, e.g. "12,4 km"; empty if it rounds to zero. */
function amount(value: number, digits: number, unit: string, words: Words): string {
  const rounded = Number(value.toFixed(digits));
  if (!(rounded > 0)) return "";
  const options = { minimumFractionDigits: digits, maximumFractionDigits: digits };
  return `${rounded.toLocaleString(words.locale, options)} ${unit}`;
}

/** What to say about a tour in a message, e.g. "12,4 km", "980 hm", "6 Fotos", "1 Notiz"; what is zero is left out. */
export function tourFacts(view: Extract<AttachmentView, { kind: "tour" }>, words: Words): string[] {
  const count = (value: number, of: Counted) => amount(value, 0, value === 1 ? of.one : of.other, words);
  return [
    amount((view.stats?.distance_m ?? 0) / 1000, 1, "km", words),
    amount(view.stats?.ascent_m ?? 0, 0, "hm", words),
    count(view.photos, words.photos),
    count(view.notes, words.notes),
  ].filter((fact) => fact !== "");
}

/**
 * The size a picture is shown at: within 320 × 320, not enlarged, at least
 * 48 px wide. One that comes without a size gets the usual shape.
 */
export function imageBox(width: number, height: number): { width: number; height: number } {
  if (!(width > 0 && height > 0)) return { width: IMAGE_MAX_PX, height: (IMAGE_MAX_PX * 3) / 4 };
  const scale = Math.min(1, IMAGE_MAX_PX / width, IMAGE_MAX_PX / height);
  return {
    width: Math.max(IMAGE_MIN_WIDTH_PX, Math.round(width * scale)),
    height: Math.max(1, Math.round(height * scale)),
  };
}

/** Listed contacts one has no conversation with yet, by name. */
export function pickable(contacts: Contact[], chats: ChatSummary[]): Contact[] {
  const talking = new Set(chats.map((c) => c.peer));
  return byName(contacts.filter((c) => c.listed && !talking.has(c.id)));
}

export function byName(contacts: Contact[]): Contact[] {
  return [...contacts].sort((a, b) => a.name.localeCompare(b.name));
}

/** The letter that stands for a person. */
export function initial(name: string): string {
  return Array.from(name.trim())[0]?.toLocaleUpperCase() ?? "?";
}

/**
 * The conversations a notice of the system is due for after a load: those
 * whose unread count rose since the last load and whose last message is not
 * one's own. `before` is the list of the last load of the same account,
 * `null` before its first one (start, sign-in, change of account): nothing
 * is told then. While the window is in front (`inFront`) nothing is told
 * either: the counters show it.
 */
export function toNotify(before: ChatSummary[] | null, after: ChatSummary[], inFront: boolean): ChatSummary[] {
  if (before === null || inFront) return [];
  const was = new Map(before.map((c) => [c.peer, c.unread]));
  return after.filter((c) => !c.last_from_me && c.unread > (was.get(c.peer) ?? 0));
}

/** What to say about a route in a message, e.g. "14,2 km", "860 hm"; what is zero or not known is left out. */
export function routeFacts(view: Extract<AttachmentView, { kind: "route" }>, words: Words): string[] {
  return [amount(view.distance_m / 1000, 1, "km", words), amount(view.ascent_m ?? 0, 0, "hm", words)].filter((fact) => fact !== "");
}

/** A place without an address, e.g. "47,61234, 11,83456" (about a metre). */
export function coordinates(lat: number, lon: number, locale: string): string {
  const options = { minimumFractionDigits: 5, maximumFractionDigits: 5 };
  return [lat, lon].map((value) => value.toLocaleString(locale, options)).join(", ");
}

/** Whether the files of a message can be asked for: also again after a failure, but not one's own, which are gone then. */
export function offersLoading(file: AttachmentFile, fromMe: boolean): boolean {
  return file === "not_fetched" || (file === "failed" && !fromMe);
}

type SentTour = Extract<AttachmentView, { kind: "tour" }>;

/** What the own tour made from a message lacks, and whether taking over again could add something. */
export function takenState(view: SentTour): { missing: number; more: boolean } {
  return { missing: view.missing, more: view.can_add > 0 };
}

/** What stands in the field after `text` could not be sent: before what was typed since. */
export function textGivenBack(text: string, typed: string): string {
  if (text === "" || typed.trim() === "") return text || typed;
  return `${text}\n${typed}`;
}

/** Whether every word of `query` is in `text`, whatever the case. */
export function found(text: string, query: string): boolean {
  const hay = text.toLocaleLowerCase();
  return query.toLocaleLowerCase().split(/\s+/).every((word) => hay.includes(word));
}

/** `text` in one line, cut after `max` characters. */
export function excerpt(text: string, max: number): string {
  const line = Array.from(text.trim().replace(/\s+/g, " "));
  return line.length > max ? `${line.slice(0, max).join("")}…` : line.join("");
}
