// What "Einstellungen → Fotoordner" says, and what it knows of the folders.
// Pure and without the DOM.

// No run-time imports, so `node --test` can load it. The page hands over its
// `t` and its locale once (`speakWith`), so the texts stay in `de.ts`.

import type { FolderReading, FolderTold, LeftOut, PhotoFolder } from "./api";
import type { MessageKey } from "./i18n";

type Say = (key: MessageKey, values?: Record<string, string | number>) => string;
let say: Say = (key) => key;
let locale: () => string = () => "de";

export function speakWith(texts: Say, inLocale: () => string): void {
  say = texts;
  locale = inLocale;
}

const whole = (n: number): string => n.toLocaleString(locale(), { maximumFractionDigits: 0 });

/** The text of a key that ends in `.one` or `.many`. */
const counted = (key: string, n: number, values: Record<string, string> = {}): string =>
  say(`${key}.${n === 1 ? "one" : "many"}` as MessageKey, { n: whole(n), ...values });

/** "1 Foto", "12.340 Fotos", "Keine Fotos". */
export const photosText = (n: number): string => (n === 0 ? say("folders.photos.none") : counted("folders.photos", n));

/** The last part of a path. */
export const folderName = (path: string): string => path.split("/").filter(Boolean).pop() ?? path;

/** The end of a path in at most `most` characters, cut before a folder if one fits. */
export function shortPath(path: string, most: number): string {
  const all = [...path];
  if (all.length <= most) return path;
  const end = all.slice(all.length - most + 1).join("");
  const cut = end.indexOf("/");
  return `…${cut < 0 ? end : end.slice(cut)}`;
}

/** About two lines of a card in the narrowest sidebar. */
const PATH_CHARS = 48;

/** A folder as it is named on its card and in questions: two may both be called "Fotos". */
export const folderPath = ({ path }: PhotoFolder): string => shortPath(path, PATH_CHARS);

/** "heute 14:05", "gestern 09:12" or "am 03.12.2026". */
function when(ms: number, now: number): string {
  const [at, today] = [new Date(ms), new Date(now)];
  const isDaysAgo = (days: number): boolean =>
    at.toDateString() === new Date(today.getFullYear(), today.getMonth(), today.getDate() - days).toDateString();
  const time = at.toLocaleTimeString(locale(), { hour: "2-digit", minute: "2-digit" });
  if (isDaysAgo(0)) return say("folders.today", { time });
  if (isDaysAgo(1)) return say("folders.yesterday", { time });
  return say("folders.on_day", { day: at.toLocaleDateString(locale(), { day: "2-digit", month: "2-digit", year: "numeric" }) });
}

/** "12.340 Fotos · zuletzt eingelesen heute 14:05". */
export function factsLine({ photos, read_at_ms, reading }: PhotoFolder, now: number): string {
  if (read_at_ms !== null) return `${photosText(photos)} · ${say("folders.read_at", { when: when(read_at_ms, now) })}`;
  if (reading === null) return `${photosText(photos)} · ${say("folders.unread")}`;
  // None yet: the progress says enough.
  return photos === 0 ? "" : photosText(photos);
}

/** What was left out at the last reading; `unreadable` stands right after `text`, as a button. Empty: nothing. */
export function leftOutLine(out: LeftOut): { text: string; unreadable: string } {
  const kinds = ["videos", "raw", "links"] as const;
  const parts = kinds.filter((kind) => out[kind] > 0).map((kind) => counted(`folders.${kind}`, out[kind]));
  const unreadable = out.unreadable === 0 ? "" : counted("folders.unreadable", out.unreadable);
  if (parts.length === 0 && unreadable === "") return { text: "", unreadable };
  const what = parts.join(", ") + (parts.length > 0 && unreadable !== "" ? ", " : "");
  return { text: say("folders.left_out", { what }), unreadable };
}

/** Below `shown` of `all` files that cannot be read. */
export function moreLine(all: number, shown: number): string {
  if (shown === 0) return say("folders.unreadable.unknown");
  return all > shown ? say("folders.unreadable.more", { n: whole(all - shown) }) : "";
}

/** `library_tidy` takes missing photos only from such a folder. */
const canTidy = ({ missing, away, read_at_ms }: PhotoFolder): boolean => missing > 0 && !away && read_at_ms !== null;

/** "17 Fotos fehlen"; empty if there is nothing to tidy. */
export const missingLine = (folder: PhotoFolder): string => (canTidy(folder) ? counted("folders.missing", folder.missing) : "");

/**
 * What is asked before tidying, which always goes over all folders. `n` is what the core says will go: a photo can be
 * missing in two folders, or also in one that is away and keeps it.
 */
export function tidyQuestion(folders: PhotoFolder[], n: number): string {
  const open = folders.filter(canTidy);
  const question =
    open.length === 1
      ? counted("folders.tidy.question", n, { name: folderPath(open[0]!) })
      : counted("folders.tidy.question.all", n);
  return `${question} ${say("folders.persons_stay")} ${say("account.photos_stay")} ${say("folders.tidy.disk")}`;
}

/** Why `library_tidy` would forget nothing. */
export const nothingToTidy = (folders: PhotoFolder[]): string =>
  say(folders.some(canTidy) ? "folders.tidy.kept" : "folders.tidied.none");

/** How many photos were forgotten. */
export const tidied = (n: number): string => counted("folders.tidied", n);

export interface TidyCore {
  /** How many photos would go. */
  count(): Promise<number>;
  /** Whether so many may go. */
  confirm(n: number): Promise<boolean>;
  /** The account is still the one it began with. */
  here(): boolean;
}

/** Asks whether to tidy, and once more if the number is another one by then. */
export async function askTidy({ count, confirm, here }: TidyCore): Promise<"yes" | "no" | "nothing"> {
  let n = await count();
  for (;;) {
    if (!here()) return "no";
    if (n === 0) return "nothing";
    if (!(await confirm(n)) || !here()) return "no";
    const now = await count();
    if (now === n) return here() ? "yes" : "no";
    n = now;
  }
}

/** Missing photos go too. How many exactly is not known: some may be in another folder. */
export function removeQuestion(folder: PhotoFolder): string {
  const name = folderPath(folder);
  const n = folder.photos + folder.missing;
  if (n === 0) return `${say("folders.remove.question.none", { name })} ${say("account.photos_stay")}`;
  return `${counted("folders.remove.question", n, { name })} ${say("folders.remove.moved")} ${say("folders.persons_stay")} ${say("account.photos_stay")}`;
}

/** Another folder is read or waits: `library_folder_remove` refuses this one, as photos may just turn up there. */
export const othersRead = ({ id }: PhotoFolder, folders: PhotoFolder[]): boolean =>
  folders.some((other) => other.id !== id && other.reading !== null);

/** How far a reading is; at 0 of 0 it looks, or waits for its turn. */
export const readingLine = ({ done, total }: FolderReading): string =>
  total === 0 ? say("folders.looking") : say("folders.reading", { done: whole(done), total: whole(total) });

/** Whether a folder waits for its turn, as far as that is known: another one is at its photos, or is the one read `now`. */
export const isWaiting = ({ id, reading }: PhotoFolder, folders: PhotoFolder[], now: string | null = null): boolean =>
  reading?.total === 0 &&
  folders.some((other) => other.id !== id && other.reading !== null && (other.reading.total > 0 || other.id === now));

/** The value of the row "Fotoordner" if the list cannot be read. */
export const rowProblem = (code: string): string => (code === "not_signed_in" ? "" : say("folders.row.failed"));

/** The value of the row "Fotoordner". */
export function rowLine(folders: PhotoFolder[]): string {
  if (folders.length === 0) return say("folders.row.none");
  if (folders.some(({ reading }) => reading !== null)) return say("folders.row.reading");
  const away = folders.filter((folder) => folder.away).length;
  const all = say("folders.row", { n: whole(folders.length) });
  return away === 0 ? all : `${all}, ${say("folders.row.away", { n: whole(away) })}`;
}

/** The codes of the commands that have a text of their own (`error.<code>`), which says all there is. */
export const FOLDER_CODES = [
  "folder_missing",
  "folder_unreadable",
  "folder_nested",
  "folder_moved",
  "in_data_folder",
  "library_broken",
  "library_newer",
  "library_unavailable",
  "library_left",
  "library_reading",
] as const;

/** The text of a code; `other` for one without. */
export function problemLine(code: string, other: MessageKey = "folders.problem.other"): string {
  const known = FOLDER_CODES.find((own) => own === code);
  return say(known ? `error.${known}` : other);
}

export interface FoldersSeen {
  folders: PhotoFolder[];
  /** Codes by the id of the folder. */
  problems: Record<string, string>;
  /** Ids of those whose reading ended since the list before, also if no list had it. */
  over: string[];
}

/** What a screen reader says: that a reading began or is over, not how far it is. Nothing at first sight. */
export function spoken(before: FoldersSeen | null, now: FoldersSeen): string {
  if (before === null) return "";
  const said = now.folders.map((folder) => {
    const last = before.folders.find(({ id }) => id === folder.id);
    const name = folderName(folder.path);
    const does = folder.reading !== null;
    const did = (last !== undefined && last.reading !== null) || (!does && now.over.includes(folder.id));
    if (did === does) return "";
    if (does) return say("folders.said.begins", { name });
    const problem = now.problems[folder.id];
    if (problem !== undefined) return say("folders.said.problem", { name, problem: problemLine(problem) });
    if (folder.away) return say("folders.said.away", { name });
    if (folder.read_at_ms === null || folder.read_at_ms === last?.read_at_ms) return say("folders.said.stopped", { name });
    return say("folders.said.read", { name, photos: photosText(folder.photos) });
  });
  return said.filter(Boolean).join(" ");
}

/** The folders of the open account as the page knows them: the list, and between two of them what is told. */
export class FolderList {
  /** `null`: not known yet. */
  folders: PhotoFolder[] | null = null;
  /** Why the last reading of a folder ended early; the list does not know it. */
  problems: Record<string, string> = {};
  /** Ids of those whose reading ended since the list before. */
  over: string[] = [];
  /** A code: why the list cannot be read. */
  failed: string | null = null;
  /** The folder that is being read, as far as it was told of: the list does not tell it from those that wait. */
  now: string | null = null;
  private readonly ended = new Set<string>();
  private asking: Promise<void> | null = null;
  /** Something happened that the answer on its way may not know. */
  private stale = false;
  /** Another number: another account is open. */
  account = 0;
  private readonly list: () => Promise<PhotoFolder[]>;
  private readonly changed: () => void;

  constructor(list: () => Promise<PhotoFolder[]>, changed: () => void) {
    this.list = list;
    this.changed = changed;
  }

  /** Reads the list; one at a time, and once more if it was asked for meanwhile. */
  refresh(): Promise<void> {
    this.stale = true;
    this.asking ??= this.ask(this.account);
    return this.asking;
  }

  /** As `told`, while nobody looks: only which folder is read. */
  hear(told: FolderTold): void {
    if (!("over" in told)) this.now = told.folder;
    else if (told.folder === this.now) this.now = null;
  }

  /** `library:reading`. */
  told(told: FolderTold): void {
    this.hear(told);
    if ("over" in told) {
      this.ended.add(told.folder);
      if (told.problem !== undefined) this.problems[told.folder] = told.problem;
      void this.refresh();
      return;
    }
    const folder = this.folders?.find(({ id }) => id === told.folder);
    // New, gone, or over: such a word can come late. The list decides.
    if (!folder?.reading) {
      void this.refresh();
      return;
    }
    this.over = [];
    folder.reading = { done: told.done, total: told.total };
    this.changed();
  }

  /** Another account is open, or none. */
  reset(): void {
    this.account++;
    this.asking = null;
    this.folders = this.failed = this.now = null;
    this.problems = {};
    this.over = [];
    this.ended.clear();
    this.changed();
  }

  private async ask(account: number): Promise<void> {
    let folders: PhotoFolder[] = [];
    let failed: string | null = null;
    do {
      this.stale = false;
      try {
        folders = await this.list();
        failed = null;
      } catch (e) {
        folders = [];
        failed = codeOf(e);
      }
      if (account !== this.account) return;
    } while (this.stale);
    this.asking = null;
    this.folders = folders;
    this.failed = failed;
    this.over = [...this.ended];
    this.ended.clear();
    const known = folders.filter(({ id, reading }) => reading === null && id in this.problems);
    this.problems = Object.fromEntries(known.map(({ id }) => [id, this.problems[id]!]));
    this.changed();
  }
}

/** The files of one folder that Base cannot read, while they are open. */
export class UnreadableFiles {
  open = false;
  /** `null`: not known yet. */
  files: string[] | null = null;
  /** Drops answers to an older question. */
  private asked = 0;
  private readonly list: () => Promise<string[]>;
  private readonly changed: () => void;
  private readonly failed: (e: unknown) => void;

  constructor(list: () => Promise<string[]>, changed: () => void, failed: (e: unknown) => void) {
    this.list = list;
    this.changed = changed;
    this.failed = failed;
  }

  toggle(): void {
    if (this.open) {
      this.close();
      return;
    }
    this.open = true;
    this.changed();
    this.again();
  }

  /** Also when the folder is gone. */
  close(): void {
    this.asked++;
    this.open = false;
    this.files = null;
    this.changed();
  }

  /** The folder was read: there may be others now. */
  again(): void {
    if (this.open) void this.ask();
  }

  private async ask(): Promise<void> {
    const asked = ++this.asked;
    try {
      const files = await this.list();
      if (asked !== this.asked) return;
      this.files = files;
      this.changed();
    } catch (e) {
      if (asked !== this.asked) return;
      this.close();
      this.failed(e);
    }
  }
}

function codeOf(e: unknown): string {
  const code = typeof e === "object" && e !== null ? (e as { code?: unknown }).code : null;
  return typeof code === "string" ? code : "unknown";
}
