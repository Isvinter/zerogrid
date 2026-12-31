/**
 * The "Touren" section: the list of tours and flights with its filters and the
 * total of the flights, import of tour packages, GPX and IGC files and photos,
 * and the tours shown on the map. Opening a tour puts its own view in place of
 * the list: name, "⋯", what and when, four tiles, tabs and "Exportieren".
 */
import { open, save } from "@tauri-apps/plugin-dialog";
import {
  ACTIVITIES,
  api,
  isCommandError,
  type Activity,
  type FlightChange,
  type ImportMode,
  type MediaDetail,
  type SectionDetail,
  type SportsChanged,
  type StartValue,
  type SyncStates,
  type TourImport,
  type ToursOverview,
  type TrackDetail,
  type TrackRecord,
  type TrackStats,
} from "./api";
import { closeMenu, listRow, openMenu, rowToFocus, visible, type BarAction } from "./action-bar";
import { bodyErrorCode, energyLine, kgText, loadGrams, sectionEnergy } from "./body-logic";
import { menuOf } from "./creative-row";
import { flightTiles } from "./flight-pane";
import {
  bodyWords,
  dateTime,
  distance,
  elevation,
  hours,
  kilometres,
  originText,
  renderRows,
  speed,
  statsRows,
} from "./format";
import { currentLocale, t, type MessageKey } from "./i18n";
import { ATTACHMENT_ICONS, icon } from "./icons";
import type { MapView } from "./map";
import { ListForms } from "./list-forms";
import { ListReads } from "./list-reads";
import { RenameQueue } from "./renames";
import { syncBadge } from "./sync";
import { SELECTED_TOUR_COLOR, TickedColors } from "./tour-colors";
import {
  beginOf,
  isFlight,
  isUsable,
  localDay,
  matches,
  totals,
  type KindFilter,
  type Period,
  type TourItem,
} from "./tour-filter";
import { GpxFiles, ImportRun, ProgressLine, speakWith, stoppedLines } from "./tour-import-gpx";
import { TourCheckView, type CheckOrigin } from "./tour-check";
import { toursKey } from "./tour-check-logic";
import { changeSports, speakWith as speakOfSports, SportsForm, SportsTurn, tickedForSport } from "./tour-sports";

speakWith(t);
speakOfSports(t);

/** Whether the user is typing in a field that is in sight; the focus is not taken from there. */
function typingInSight(): boolean {
  const active = document.activeElement;
  if (!(active instanceof HTMLElement) || !visible(active)) return false;
  if (active instanceof HTMLInputElement) return !["checkbox", "radio", "button", "range"].includes(active.type);
  return active instanceof HTMLTextAreaElement || active instanceof HTMLSelectElement || active.isContentEditable;
}

/** What the panel needs from the page around it. */
export interface ToursHost {
  showMessage(text: string): void;
  /** What stands in the message line. */
  messageText(): string;
  /** Tells it on the sign-in page if that is there; else returns `false`. */
  tellAtSignIn(text: string): boolean;
  showError(e: unknown): void;
  /** A notice that came by itself: it must not take away a message's button. */
  showNotice(text: string): void;
  /** Clears the message line after a name was committed; a message with a button stays. */
  clearMessage(): void;
  /** Logs an error and returns its text for the user. */
  describeError(e: unknown): string;
  /** Asks a yes/no question. */
  confirm(text: string): Promise<boolean>;
  /** The activity for a GPX file that names none (chosen in the recording tools). */
  gpxActivity(): Activity;
  /** Saves the notes being typed; `false` if one could not be saved. */
  saveNotes(): Promise<boolean>;
  /** "Senden an …" for the open tour. */
  send(tour: string): void;
  /** "Buch erstellen" with these tours. */
  makeBook(tours: string[]): void;
  /** A tour began or ceased to count: the statistics are computed anew. */
  countsChanged(): void;
  /** "Körperdaten fehlen" at a tour: the body data are to be entered. */
  openBody(): void;
}

export type TourTab = "logbook" | "photos" | "notes" | "sections";
const TABS: TourTab[] = ["logbook", "photos", "notes", "sections"];
/** The one a tour opens with, and the one shown if the one asked for is not there. */
const FIRST_TAB = { flight: "logbook", tour: "photos" } as const;

/** What to do with the parts of a tour that are not in the core yet. */
export interface DeleteHandler {
  /** The tour is about to be deleted; it waits for this. `false`: it must stay, and the user knows why. */
  before(id: string): Promise<boolean>;
  /** The tour is deleted. */
  after(id: string): void;
}

/** A tour that photos can go into. `item` is `null` for a new flight, of which the import only gives the id. */
interface PhotoTarget {
  id: string;
  item: TourItem | null;
}

/** What came of the files of one import, for its summary. */
interface ImportResult {
  /** The account it began in, see `account` of the panel. */
  account: string | null;
  run: ImportRun;
  /** The last tour or flight imported. */
  tour: PhotoTarget | null;
  /** The tours that were changed. */
  changed: Set<string>;
  gpx: GpxFiles;
  /** Flights from IGC files: new ones, files that were there already, and those with or behind a question. */
  flights: { imported: number; known: number; waiting: number };
  /** Photos and notes added; `null` if none were to be. */
  media: number | null;
  /** Files of deleted tours and flights that are to stay deleted. */
  skipped: string[];
  /** Photos that had no tour to go to. */
  homeless: string[];
  failed: string[];
  /** Why tour files failed. */
  reasons: string[];
}

/** What one read of the list brings: the tours and flights, and their sync states. */
interface ListRead {
  overview: ToursOverview;
  states: SyncStates;
  /** The number of the read of the states, see `ToursPanel.statesRead`. */
  statesRead: number;
}

/** Image files that `importPaths` adds as photos to the selected tour. */
export const PHOTO_EXTENSIONS = ["jpg", "jpeg", "png", "heic", "heif", "webp"];

const $ = <T extends HTMLElement>(id: string): T => document.getElementById(id) as T;

const extension = (path: string) => path.split(/[\\/]/).pop()!.split(".").pop()!.toLowerCase();
const fileName = (path: string) => path.split(/[\\/]/).pop() ?? path;

/** How long the end of an import waits for the page to hear of the change of the account. */
const ACCOUNT_WAIT_MS = 2000;
const ACCOUNT_POLL_MS = 50;

/** How many file names a message has at most. */
const NAMES_SHOWN = 3;

/** "keine Fotos", "1 Foto", "2 Fotos" */
function amount(what: "files" | "photos" | "notes" | "flights" | "originals", count: number): string {
  return t(`count.${what}.${count === 0 ? "none" : count === 1 ? "one" : "many"}`, { count });
}

/** More than enough, and at most 240 bytes. */
const MAX_NAME = 60;

/** A safe name for the IGC file of a recording, else of its flight; neither hidden nor a path. */
export function igcName(recording: string | null, title: string): string {
  const safe = (name: string) => {
    const letters = [...name.replace(/\.igc$/i, "").replace(/[^\p{L}\p{N} ._-]/gu, "_").replace(/^[ .]+/, "")];
    return letters.slice(0, MAX_NAME).join("").trim();
  };
  return `${safe(recording ?? "") || safe(title) || t("activity.flight")}.igc`;
}

/** A message about files: how many, and their names, shortened if there are many. */
function aboutFiles(
  key: "tours.import.failed" | "tours.import.unsupported" | "tours.import.skipped",
  paths: string[],
): string {
  const names = paths.slice(0, NAMES_SHOWN).map(fileName).join(", ");
  const more = paths.length - NAMES_SHOWN;
  return t(key, {
    files: amount("files", paths.length),
    names: more > 0 ? t("tours.import.more", { names, count: more }) : names,
  });
}

const tourItem = (record: TrackRecord): TourItem => ({ record, activities: [record.activity], flight: null });

/** A day such as "14.11.2026"; "–" if the time is damaged. */
export function day(ms: number): string {
  return isUsable(ms) ? new Date(ms).toLocaleDateString(currentLocale(), { dateStyle: "medium" }) : "–";
}

/** A time of day such as "10:12"; "–" if the time is damaged. */
export function clock(ms: number): string {
  const options = { hour: "2-digit", minute: "2-digit" } as const;
  return isUsable(ms) ? new Date(ms).toLocaleTimeString(currentLocale(), options) : "–";
}

/** The second line of an entry: the day, the duration if it is known, and what is special about a flight. */
function metaOf({ record, flight }: TourItem, begin: number): string {
  const parts = [day(begin)];
  if (isFlight(record)) {
    if (flight && flight.duration_s !== null) parts.push(hours(flight.duration_s));
    if (flight?.has_track === false) parts.push(t("flights.no_track"));
    if (flight?.confirmed === false) parts.push(t("flights.no_takeoff"));
  } else if (record.stats && record.stats.total_time_s > 0) {
    parts.push(hours(record.stats.total_time_s));
  }
  return parts.join(" · ");
}

/** The four tiles of a tour; "–" for each without statistics. */
function tourTiles(stats: TrackStats | null): [MessageKey, string][] {
  return [
    ["tours.tile.distance", stats ? kilometres(stats.distance_m) : "–"],
    ["tours.tile.ascent", stats ? `${elevation(stats.ascent_m)} ↑` : "–"],
    ["tours.tile.duration", stats ? hours(stats.total_time_s) : "–"],
    ["tours.tile.speed", stats ? speed(stats.avg_moving_speed_mps) : "–"],
  ];
}

/** Tiles of a label, a number and its unit, which is what follows the number ("12,30 km", "850 m ↑"). */
function renderTiles(target: HTMLElement, tiles: [MessageKey, string][]): void {
  target.replaceChildren(
    ...tiles.map(([key, text]) => {
      const [, number = text, unit = ""] = /^(.*\d)\s+(\D+)$/.exec(text) ?? [];
      const tile = document.createElement("div");
      tile.className = "zg-tile";
      const label = document.createElement("span");
      label.className = "zg-tile-label";
      label.textContent = t(key);
      const value = document.createElement("span");
      value.className = "zg-tile-value";
      value.textContent = number;
      tile.append(label, value);
      if (unit) {
        const small = document.createElement("span");
        small.className = "zg-tile-unit";
        small.textContent = unit;
        tile.append(small);
      }
      return tile;
    }),
  );
}

/**
 * Puts the sports into a choice, with "Gemischt" first while `mixed`: then no
 * sport is chosen, so that choosing any is a change.
 */
function showSports(select: HTMLSelectElement, value: Activity, mixed: boolean): void {
  const wanted = [...(mixed ? ["mixed"] : []), ...ACTIVITIES];
  if ([...select.options].map((option) => option.value).join() !== wanted.join()) {
    const options = ACTIVITIES.map((activity) => new Option(t(`activity.${activity}`), activity));
    if (mixed) {
      const placeholder = new Option(t("tours.activity_mixed"), "mixed");
      placeholder.disabled = true;
      options.unshift(placeholder);
    }
    select.replaceChildren(...options);
  }
  select.value = mixed ? "mixed" : value;
}

/** Whether the sections, rests aside, are not all of the tour's sport. */
function mixedSports({ record, sections }: TrackDetail): boolean {
  return sections.some((section) => section.reason !== "rest" && section.activity !== record.activity);
}

function fillSelect(id: string, label: string, options: [string, string][]): void {
  const select = $<HTMLSelectElement>(id);
  select.setAttribute("aria-label", label);
  select.replaceChildren(...options.map(([value, text]) => new Option(text, value)));
}

export class ToursPanel {
  /** For the self-test only: answers questions instead of the dialog. */
  autoConfirm: ((question: string) => boolean) | null = null;
  /** For the self-test only: where to save a file of this name, instead of the dialog. */
  autoSave: ((name: string) => string | null) | null = null;

  private items: TourItem[] = [];
  private start: StartValue = { flights: 0, minutes: null };
  private kind: KindFilter = "all";
  private period: Period = { kind: "all" };
  private selectedId: string | null = null;
  /** The tour selected last, also if none is now. */
  private lastSelected: string | null = null;
  private detail: TrackDetail | null = null;
  /** Tours ticked to be shown besides the selected one. */
  private readonly ticked = new Set<string>();
  private readonly colors = new TickedColors();
  /** Details (line, sections, media) of the shown tours, loaded once. */
  private readonly details = new Map<string, TrackDetail>();
  private section: number | null = null;
  private tab: TourTab = "logbook";
  /** Where the list was scrolled to when a tour was opened. */
  private listScroll = 0;
  /** The name of the account open, for the line under the name of a tour. */
  private person: string | null = null;
  /** Counts selections so that a slow, older one does not overwrite a newer one. */
  private request = 0;
  /** Counts `showOnMap` calls, for the same reason. */
  private drawing = 0;
  /** Imports run one after the other, see `importPaths`. */
  private imports: Promise<void> = Promise.resolve();
  private importsLeft = 0;
  private readonly importLine = new ProgressLine({
    text: () => this.host.messageText(),
    show: (text) => this.host.showMessage(text),
  });
  /** The summaries of the imports since none was left. */
  private summary: string[] = [];
  /** Counts `replaceMedia` calls, see `load`. */
  private replaced = 0;
  /** Numbers the loads of a tour that may be shown, so that an older one cannot overwrite a newer one. */
  private loads = 0;
  /** The number of the newest load that was taken over, for each tour. */
  private taken = new Map<string, number>();
  /** The tour whose name is in the name field. */
  private nameOf: string | null = null;
  /** Whether the user typed what is in the name field (the `input` event, never a comparison). */
  private typed = false;
  /** The name typed last, which counts once however often it is sent. */
  private lastName = "";
  private nameEdits = 0;
  /** The tours being deleted, also while the user is asked. */
  private readonly deleting = new Set<string>();
  /** While a change of sport is under way the choices are locked. */
  private readonly sportsTurn = new SportsTurn(() => this.showActivityChoices());
  readonly forms = new ListForms($("track-import"));
  private changingCounts: { id: string; counts: boolean } | null = null;
  /** The tour whose extra load is in its field. */
  private loadOf: string | null = null;
  /** Whether the user typed what is in the field of the extra load and it is not stored yet. */
  private loadTyped = false;
  /** The extra load being stored, so that Enter and leaving the field store it once. */
  private storingLoad: { id: string; grams: number | null } | null = null;
  private readonly sportsForm = new SportsForm(ACTIVITIES, {
    ticked: () => tickedForSport(this.items, this.ticked, (item) => this.fits(item)),
    knows: (id) => this.knows(id),
    change: (ids, activity) => this.changeSports(ids, activity),
    forms: this.forms,
  });
  /** "Touren prüfen", in place of the list. */
  readonly check: TourCheckView;
  private readonly names = new RenameQueue(
    (id, name) => this.storeName(id, name),
    (id, name) => this.renameFailed(id, name),
  );
  private readonly reads = new ListReads<ListRead>(
    async () => {
      const [overview, states] = await Promise.all([api.toursOverview(), this.readStates()]);
      return { overview, ...states };
    },
    (read) => this.applyRead(read),
  );
  /** Whose tours these are; `null` without accounts, or while nobody is signed in. */
  private account: string | null = null;
  /** Whether an account is open: only then do tours and flights have a sign of their sync state. */
  private syncing = false;
  /** The sync state of each tour and flight of the open account, read with the list. */
  private states: SyncStates = {};
  /** Numbers the reads of the states; an older one does not replace a newer one. */
  private statesRead = 0;
  private statesShown = 0;
  /** Counts the changes of the account: what began for the last one is not applied. */
  private accountEpoch = 0;
  private readonly overviewListeners: ((overview: ToursOverview) => void)[] = [];
  private readonly listeners: ((detail: TrackDetail | null) => void)[] = [];
  private countPhotos: () => number = () => 0;
  private readonly renameHandlers: (() => void)[] = [];
  private readonly deleteHandlers: DeleteHandler[] = [];
  private readonly shownListeners: ((details: TrackDetail[]) => void)[] = [];

  constructor(
    private readonly view: MapView,
    private readonly host: ToursHost,
  ) {
    $("track-import").addEventListener(
      "click",
      this.action(async () => {
        const picked = await open({
          multiple: true,
          filters: [
            // Both, as the dialog heeds the case, and some devices write capitals.
            { name: t("dialog.tour_files"), extensions: ["zip", "gpx", "igc", "IGC", ...PHOTO_EXTENSIONS] },
          ],
        });
        if (picked) await this.importPaths(picked);
      }),
    );
    this.check = new TourCheckView({
      account: () => this.account,
      tour: (id) => {
        const item = this.item(id);
        return item && { title: this.titleOfItem(item), day: day(beginOf(item)) };
      },
      key: () => toursKey(this.items, this.states),
      openTour: (id) => this.openRow(id),
      changeSports: (ids, activity) => this.changeSports(ids, activity),
      shown: () => this.showOpen(this.detail !== null),
      left: () => $("tour-list-more").focus({ preventScroll: true }),
      clearMessage: () => this.host.showMessage(""),
      showError: (e) => this.host.showError(e),
    });
    this.onOverview(() => this.check.toursChanged());
    const check = { id: "check", label: t("tours.check.menu"), run: this.action(() => this.check.open()) };
    menuOf($("tour-list-more"), () => [this.sportsForm.entry(), check], t("tours.more"));
    $("track-export").addEventListener(
      "click",
      this.action(async () => {
        // The tour shown now, whichever is shown after the dialog. The same below.
        const shown = this.detail;
        if (!shown) return;
        if (isFlight(shown.record)) {
          await this.exportIgc(shown);
          return;
        }
        const { id } = shown.record;
        const name = $<HTMLInputElement>("track-name").value.replace(/[^\p{L}\p{N} ._-]/gu, "_");
        const path = await save({ defaultPath: `${name}.gpx`, filters: [{ name: t("dialog.gpx"), extensions: ["gpx"] }] });
        if (!path) return;
        await api.trackExportGpx(id, path);
        this.host.showMessage(t("tracks.exported", { path }));
      }),
    );
    $("track-send").addEventListener(
      "click",
      this.action(async () => {
        const id = this.detail?.record.id;
        // What was typed goes along; the error of a name is shown by then.
        if (id === undefined || !(await this.commitName())) return;
        if (!(await this.host.saveNotes())) {
          this.host.showMessage(t("tours.send_unsaved"));
          return;
        }
        // Closed, or another tour, meanwhile.
        if (this.detail?.record.id === id && visible($("track-send"))) this.host.send(id);
      }),
    );
    $("energy-body").addEventListener("click", () => this.host.openBody());
    const load = $<HTMLInputElement>("energy-load");
    load.addEventListener("input", () => {
      this.loadTyped = true;
    });
    // Like the name: stored with Enter and when the field is left.
    load.addEventListener("keydown", (e) => {
      if (e.key !== "Enter") return;
      e.preventDefault();
      void this.commitLoad();
    });
    load.addEventListener("change", () => void this.commitLoad());
    $("tour-origin-icon").innerHTML = ATTACHMENT_ICONS.origin;
    const counts = $<HTMLInputElement>("tour-counts");
    counts.addEventListener("change", () => {
      const id = this.detail?.record.id;
      if (id !== undefined) void this.changeCounts(id, counts.checked);
    });
    // Not `action()`: going back takes no message away.
    $("track-back").addEventListener("click", () => {
      const open = this.selectedId;
      this.close()
        .then(() => this.focusList(open))
        .catch((e) => this.host.showError(e));
    });
    const more = $("track-more");
    more.innerHTML = icon("more", 18);
    more.title = t("action.more");
    more.setAttribute("aria-label", t("action.more"));
    more.addEventListener("click", () => {
      // A tour that is still being loaded has no actions yet.
      if (!this.detail) return;
      if (more.getAttribute("aria-expanded") === "true") {
        closeMenu(more);
        return;
      }
      const list = () => rowToFocus($("track-list"));
      const remove = this.action(async () => {
        await this.deleteShown();
        this.focusList(null);
      });
      const items: BarAction[] = [{ id: "delete", label: t("tracks.delete"), danger: true, run: remove }];
      // There are no books of flights.
      if (!isFlight(this.detail.record)) {
        items.unshift({ id: "book", label: t("tracks.book"), run: () => this.host.makeBook(this.toursForBook()) });
      }
      openMenu(more, items, list);
    });
    // Not `action()`: committing a name by leaving the field must not take away a message with a button
    // (leaving the field for "Anzeigen" would remove the button before its click).
    const nameField = $<HTMLInputElement>("track-name");
    nameField.addEventListener("input", () => {
      this.typed = true;
    });
    nameField.addEventListener("change", () => {
      this.host.clearMessage();
      void this.commitName();
    });
    const activity = $<HTMLSelectElement>("track-activity");
    activity.setAttribute("aria-label", t("tours.activity"));
    activity.addEventListener("change", () => {
      const shown = this.detail;
      if (shown) void this.changeActivity(shown.record.id, null, activity.value as Activity);
    });
    for (const button of document.querySelectorAll<HTMLButtonElement>("#track-detail .tabs [data-tab]")) {
      button.addEventListener("click", () => this.showTab(button.dataset.tab as TourTab));
    }
    this.showTab(this.tab);
    fillSelect("tour-kind", t("tours.kind"), [
      ["all", t("tours.kind.all")],
      ["flight", t("tours.kind.flight")],
      ...ACTIVITIES.map((activity): [string, string] => [activity, t(`activity.${activity}`)]),
    ]);
    fillSelect(
      "tour-period",
      t("tours.period"),
      (["all", "this_year", "last_year", "range"] as const).map((kind) => [kind, t(`tours.period.${kind}`)]),
    );
    this.resetFilters();
    for (const id of ["tour-kind", "tour-period", "tour-from", "tour-to"]) {
      $(id).addEventListener("change", () => {
        this.readFilters();
        this.filtersChanged();
      });
    }
  }

  /**
   * Back to the list, or to "Touren prüfen". A name that was typed is saved first; if that fails,
   * the tour stays open, as it does for "Anzeigen".
   */
  async close(): Promise<void> {
    if (!(await this.commitName())) return;
    await this.select(null);
  }

  /** Shows "Touren prüfen" for who comes from another area; an open tour goes, unless its name cannot be saved. */
  async checkFrom(origin: CheckOrigin): Promise<void> {
    if (this.selectedId !== null) await this.close();
    if (this.selectedId === null) await this.check.open(origin);
  }

  /**
   * The user opened tour `id` from the list: the focus goes to "‹", in the
   * view that took the place of the list. Not if another tour is open by now
   * or the user types somewhere.
   */
  private focusOpen(id: string): void {
    if (this.detail?.record.id !== id || typingInSight()) return;
    $("track-back").focus({ preventScroll: true });
  }

  /**
   * The user went back to the list, or deleted the open tour: the focus goes to
   * the row of tour `id` (else the first row), instead of being lost with the
   * view; if "Touren prüfen" is there instead, it knows where. Not if a tour is
   * open again or the user types somewhere.
   */
  private focusList(id: string | null): void {
    if (this.selectedId !== null || typingInSight()) return;
    if (this.check.isOpen()) {
      this.check.focusRow(id);
      return;
    }
    const row = rowToFocus($("track-list"), id ?? undefined);
    if (visible(row)) row.focus({ preventScroll: true });
  }

  /** Who is signed in, named under the name of a tour; `null`: nobody. */
  setPerson(name: string | null): void {
    this.person = name;
    this.renderHead();
  }

  /** The selected tour with its sections and media, if one is selected. */
  selected(): TrackDetail | null {
    return this.detail;
  }

  /**
   * Calls `handler` whenever the selected tour or its details change (also with
   * `null`), e.g. for the photos and notes of the selected tour.
   */
  onSelect(handler: (detail: TrackDetail | null) => void): void {
    this.listeners.push(handler);
  }

  /**
   * Calls `handler` with the details of every tour on the map (the selected
   * and the ticked ones) whenever that set or one of them changes, e.g. for
   * their photo pins.
   */
  onShown(handler: (details: TrackDetail[]) => void): void {
    this.shownListeners.push(handler);
  }

  /** Calls `handler` with every overview that is taken over; `item` has its tours by then. */
  onOverview(handler: (overview: ToursOverview) => void): void {
    this.overviewListeners.push(handler);
  }

  /** Calls `handler` when a tour got another name here, once that is stored. */
  onRename(handler: () => void): void {
    this.renameHandlers.push(handler);
  }

  /** Calls `handler` when the user deletes a tour. */
  onDelete(handler: DeleteHandler): void {
    this.deleteHandlers.push(handler);
  }

  /** Index of the highlighted section of the selected tour. */
  selectedSection(): number | null {
    return this.section;
  }

  /**
   * Reloads the list, e.g. after a recording or an import. Reads of the list
   * run one at a time (see `ListReads`); when this returns, a list read after
   * the call is shown and drawn.
   */
  async refresh(): Promise<void> {
    await this.reads.refresh();
    await this.afterRead();
  }

  /** Shows the list that was read, and on the map what of it is shown. */
  private async afterRead(): Promise<void> {
    // Only the drawing waits for anything but the read; it cannot hold up another read.
    if (this.selectedId && !this.knows(this.selectedId)) await this.select(null);
    this.renderList();
    this.renderControls();
    await this.showOnMap();
  }

  /**
   * Another account is open, or none: nothing of the last one stays shown,
   * neither the selection, the ticks, the filters nor what was loaded of its
   * tours. A read that began before is not applied.
   */
  async accountChanged(): Promise<void> {
    this.accountEpoch++;
    this.reads.changed();
    for (const id of [...this.ticked]) this.untick(id);
    this.details.clear();
    this.lastSelected = null;
    this.sportsForm.reset();
    this.check.reset();
    // An extra load typed for a tour of the last account is not stored for it.
    this.loadOf = null;
    this.loadTyped = false;
    this.resetFilters();
    await this.select(null);
    await this.refresh();
  }

  /** The user whose account is open; without one, no tour or flight has a sign of its sync state. */
  setAccount(account: string | null): void {
    // It may name files of the last account.
    if (account !== this.account) this.summary = [];
    this.account = account;
    const on = account !== null;
    if (on === this.syncing) return;
    this.syncing = on;
    this.states = {};
    this.statesShown = ++this.statesRead;
    this.renderList();
  }

  /** Reads the sync states of the tours, one call for the whole list; none without an account. */
  private async readStates(): Promise<{ states: SyncStates; statesRead: number }> {
    const statesRead = ++this.statesRead;
    if (!this.syncing) return { states: {}, statesRead };
    try {
      return { states: await api.syncStates(), statesRead };
    } catch (e) {
      // Without them the list is shown all the same, only without signs.
      api.log("error", `sync states: ${isCommandError(e) ? e.code : String(e)}`);
      return { states: {}, statesRead };
    }
  }

  /** Takes over states that are newer than the ones shown. */
  private takeStates(states: SyncStates, statesRead: number): boolean {
    if (statesRead < this.statesShown) return false;
    this.statesShown = statesRead;
    this.states = states;
    return true;
  }

  /** A round ended: the signs are read again, the list stays as it is. */
  refreshStates(): void {
    if (!this.syncing) return;
    void this.readStates().then(({ states, statesRead }) => {
      const keys = Object.keys(states);
      const same =
        keys.length === Object.keys(this.states).length && keys.every((id) => states[id] === this.states[id]);
      // Unchanged, the list stays as it is: nothing under the pointer is replaced.
      if (this.takeStates(states, statesRead) && !same) this.renderList();
    });
  }

  /**
   * A round took these tours from the server. The list is read again without
   * a message; selection, scroll position and filters stay. A tour on the map
   * is loaded again, but what the user is typing stays, see `received`. If
   * the selected tour was deleted, its view closes with a notice.
   */
  async synced(ids: string[]): Promise<void> {
    const epoch = this.accountEpoch;
    const open = this.selectedId;
    const check = this.check.toursTaken();
    await this.reads.refresh();
    if (epoch !== this.accountEpoch) return;
    if (ids.some((id) => this.isTour(id))) check();
    const gone = ids.filter((id) => !this.knows(id));
    for (const id of gone) {
      this.untick(id);
      this.details.delete(id);
      this.names.forget(id);
      if (this.nameOf === id) this.typed = false;
      // What was typed for it goes with it, before nothing is selected, which would save it.
      for (const handler of this.deleteHandlers) handler.after(id);
    }
    const closed = open !== null && gone.includes(open) && this.selectedId === open;
    await this.afterRead();
    if (closed) this.notice(t("sync.deleted_elsewhere"));
    const loads = await Promise.allSettled(ids.filter((id) => this.knows(id)).map((id) => this.loadAgain(id)));
    for (const load of loads) if (load.status === "rejected") throw load.reason;
  }

  /** Takes over what was read (at once after the read, nothing waits). */
  private applyRead({ overview, states, statesRead }: ListRead): void {
    this.takeStates(states, statesRead);
    this.applyOverview(overview);
  }

  private applyOverview(overview: ToursOverview): void {
    const flights = new Map(overview.flights.map((flight) => [flight.id, flight]));
    this.items = overview.tracks
      .filter((record) => record.state === "finished")
      .map((record): TourItem => ({
        record,
        activities: overview.activities[record.id] ?? [record.activity],
        flight: isFlight(record) ? (flights.get(record.id) ?? null) : null,
      }))
      .sort((a, b) => beginOf(b) - beginOf(a));
    this.start = overview.start_value;
    const known = new Set(this.items.map(({ record }) => record.id));
    for (const id of [...this.ticked]) {
      const item = this.item(id);
      if (!item) this.details.delete(id);
      if (!item || !this.hasBox(item)) this.untick(id);
    }
    this.names.keepOnly(known);
    for (const listener of this.overviewListeners) listener(overview);
  }

  private untick(id: string): void {
    this.ticked.delete(id);
    this.colors.remove(id);
  }

  /** Whether the list has a box for it to be shown on the map: not for flights without a track. */
  private hasBox({ record, flight }: TourItem): boolean {
    return !isFlight(record) || flight?.has_track === true;
  }

  // --- filters ---------------------------------------------------------------

  private readFilters(): void {
    const value = (id: string) => $<HTMLInputElement | HTMLSelectElement>(id).value;
    this.kind = value("tour-kind") as KindFilter;
    const kind = value("tour-period") as Period["kind"];
    this.period = kind === "range" ? { kind, from: value("tour-from"), to: value("tour-to") } : { kind };
    $("tour-range").hidden = kind !== "range";
  }

  private resetFilters(): void {
    $<HTMLSelectElement>("tour-kind").value = "all";
    $<HTMLSelectElement>("tour-period").value = "all";
    for (const id of ["tour-from", "tour-to"]) $<HTMLInputElement>(id).value = "";
    this.readFilters();
  }

  private filtersChanged(): void {
    this.renderList();
    this.showOnMap().catch((e) => this.host.showError(e));
  }

  private fits(item: TourItem): boolean {
    return matches(item, this.kind, this.period, localDay(Date.now()));
  }

  /**
   * Resets both filters if they hide the tour. If it is too new for the list,
   * that is read first.
   */
  reveal(id: string): void {
    const item = this.item(id);
    if (item) {
      if (this.fits(item)) return;
      this.resetFilters();
      this.filtersChanged();
      return;
    }
    this.refresh()
      .then(() => {
        if (this.knows(id)) this.reveal(id);
      })
      .catch((e) => this.host.showError(e));
  }

  /**
   * Shows only the flights, and resets the period if it hides this one. If it
   * is too new for the list, that is read first.
   */
  revealFlight(id: string): void {
    const item = this.item(id);
    if (!item) {
      this.refresh()
        .then(() => {
          if (this.knows(id)) this.revealFlight(id);
        })
        .catch((e) => this.host.showError(e));
      return;
    }
    $<HTMLSelectElement>("tour-kind").value = "flight";
    this.readFilters();
    if (!this.fits(item)) {
      $<HTMLSelectElement>("tour-period").value = "all";
      this.readFilters();
    }
    this.filtersChanged();
  }

  /**
   * Saves a name that was typed for the tour shown, if there is one, and waits
   * for the renames of this tour that are asked for. `false` if the last one
   * could not be stored (the error is shown by then): nothing may go on as if
   * the name were saved, and the typed name stays in the field.
   */
  commitName(): Promise<boolean> {
    const id = this.nameOf;
    if (id === null) return Promise.resolve(true);
    if (this.typed && this.detail?.record.id === id) {
      const name = $<HTMLInputElement>("track-name").value.trim();
      // An emptied name is not sent.
      if (name !== "") {
        this.typed = false;
        if (name !== this.names.baseline(id)) {
          const typed = `${id} ${name}`;
          if (typed !== this.lastName) this.nameEdits += 1;
          this.lastName = typed;
          void this.names.request(id, name);
        }
      }
    }
    return this.names.settled(id);
  }

  /** Like `commitName`, but also waits for the renames of all other tours. */
  saveNames(): Promise<boolean> {
    void this.commitName();
    return this.names.allSettled();
  }

  /** Counts the names typed, but not further tries to save one. */
  newEdits(): number {
    return this.nameEdits;
  }

  /**
   * Whether the tour in the name field has a typed name that is not committed,
   * or a rename that is not done. An emptied name is not sent, so it does not
   * count. For "Anzeigen" to ask, synchronously, right before it opens a tour.
   */
  nameUnsaved(): boolean {
    const id = this.nameOf;
    if (id === null || this.detail?.record.id !== id) return false;
    const typed = this.typed && $<HTMLInputElement>("track-name").value.trim() !== "";
    return typed || this.names.pendingName(id) !== undefined;
  }

  /**
   * Gives the tour (`index` `null`) or one of its sections another sport. A
   * name or note being typed is saved first; if that fails, nothing changes.
   * The choices are locked until the core answered, and show the stored sport
   * again if the change failed.
   */
  private async changeActivity(id: string, index: number | null, activity: Activity): Promise<void> {
    if (this.sportsTurn.busy) return;
    await this.sportsTurn.run(() => this.changeActivityNow(id, index, activity));
    this.focusActivity(index);
  }

  private async changeActivityNow(id: string, index: number | null, activity: Activity): Promise<void> {
    this.host.showMessage("");
    try {
      // Its error is shown by then.
      if (!(await this.commitName())) return;
      if (!(await this.host.saveNotes())) {
        this.host.showMessage(t("tours.activity_unsaved"));
        return;
      }
      let detail: TrackDetail;
      try {
        detail =
          index === null
            ? await api.trackSetActivity(id, activity)
            : await api.trackSetSectionActivity(id, index, activity);
      } catch (e) {
        if (!isCommandError(e) || e.code !== "not_fetched_yet") throw e;
        // The view did not know yet: loaded again, it shows the choices locked.
        this.host.showMessage(t("tours.activity_needs_points"));
        await this.loadAgain(id);
        return;
      }
      await this.activityChanged(detail);
    } catch (e) {
      this.host.showError(e);
    }
  }

  /**
   * Gives many tours another sport, and says what became of them. What is
   * being typed in the open tour is saved first, as for one tour. It waits
   * for a change of sport under way; if another account is open by then,
   * nothing happens. For what it returns see `changeSports` of tour-sports.ts.
   */
  changeSports(ids: string[], activity: Activity): Promise<SportsChanged> {
    const { account, accountEpoch } = this;
    const moved = () => accountEpoch !== this.accountEpoch;
    return this.sportsTurn.run(() =>
      changeSports(ids, activity, {
        save: async () => {
          // Its error is shown by then.
          if (!(await this.commitName())) return false;
          if (await this.host.saveNotes()) return true;
          if (!moved()) this.host.showMessage(t("tours.activity_unsaved"));
          return false;
        },
        store: (which, sport) => api.toursSetActivity(which, sport, account),
        read: (changed) => this.sportsChanged(changed),
        moved,
        tell: (text) => this.host.showMessage(text),
        failed: (e) => this.host.showError(e),
        describe: (e) => this.host.describeError(e),
      }),
    );
  }

  /** The sport of these tours changed in the core: list, map and the open tour show it. */
  private sportsChanged(ids: string[]): (() => Promise<void>)[] {
    // A list read or a load that began before does not know it: they are made again.
    this.reads.changed();
    this.replaced += 1;
    const open = this.selectedId;
    // The map loads those it shows once the list is read, and draws them together.
    for (const id of ids) if (id !== open) this.details.delete(id);
    const steps = [() => this.refresh()];
    if (open !== null && ids.includes(open)) steps.push(() => this.loadAgain(open));
    return steps;
  }

  /** "Zählt in meiner Statistik" of a tour taken over; locked until the core answered, then as it is stored. */
  private async changeCounts(id: string, counts: boolean): Promise<void> {
    if (this.changingCounts !== null) return;
    const epoch = this.accountEpoch;
    const box = $<HTMLInputElement>("tour-counts");
    const focused = document.activeElement === box;
    this.changingCounts = { id, counts };
    box.disabled = true;
    this.host.showMessage("");
    try {
      await api.trackSetCounts(id, counts);
      if (epoch !== this.accountEpoch) return;
      for (const record of [this.item(id)?.record, this.details.get(id)?.record, this.detail?.record]) {
        if (record?.id === id) record.counts = counts;
      }
      this.host.countsChanged();
      // A read of the list or the tour that began before does not know it.
      this.reads.changed();
      await this.received(id);
    } catch (e) {
      // Another account is open by now: it hears nothing of this.
      if (epoch === this.accountEpoch) this.host.showError(e);
    } finally {
      this.changingCounts = null;
      box.disabled = false;
      this.showOrigin();
      if (focused && document.activeElement === document.body && visible(box)) box.focus({ preventScroll: true });
    }
  }

  /** Where a tour taken over came from, and whether it counts; nothing for one's own. */
  private showOrigin(): void {
    const record = this.detail?.record;
    if (!record) return;
    const origin = originText(record.taken_from);
    $("tour-origin").hidden = origin === null;
    $("tour-origin-text").textContent = origin ?? "";
    // While a change of this tour is under way it shows what was chosen.
    const changing = this.changingCounts?.id === record.id ? this.changingCounts : record;
    $<HTMLInputElement>("tour-counts").checked = changing.counts;
  }

  /** Takes over the tour as the core returned it after a change of sport: view, map, list. */
  private async activityChanged(detail: TrackDetail): Promise<void> {
    const { id } = detail.record;
    // A list read or a load that began before does not know it: they are made again.
    this.reads.changed();
    this.replaced += 1;
    const item = this.item(id);
    if (item) {
      item.record = detail.record;
      item.activities = [
        ...new Set(detail.sections.filter((section) => section.reason !== "rest").map((section) => section.activity)),
      ];
    }
    if (this.take(id, ++this.loads)) {
      this.details.set(id, detail);
      if (this.selectedId === id) {
        this.keepSection(detail);
        this.setDetail(detail);
      }
    }
    this.renderList();
    await this.showOnMap();
    this.refresh().catch((e) => this.host.showError(e));
  }

  /**
   * The choices of sport show what is stored, locked while a change is under
   * way or the points of the tour are not here.
   */
  private showActivityChoices(): void {
    const detail = this.detail;
    const head = $<HTMLSelectElement>("track-activity");
    const tour = detail !== null && !isFlight(detail.record);
    head.hidden = !tour;
    $("track-activity-hint").hidden = !tour || detail.points_here;
    if (!tour) return;
    const locked = this.sportsTurn.busy || !detail.points_here;
    showSports(head, detail.record.activity, mixedSports(detail));
    head.disabled = locked;
    for (const choice of document.querySelectorAll<HTMLSelectElement>("#tab-sections select")) {
      const section = detail.sections.find(({ index }) => index === Number(choice.dataset.index));
      if (section) choice.value = section.activity;
      choice.disabled = locked;
    }
  }

  /**
   * Locking took the focus from the choice that was used: it goes back to it,
   * unless the user went elsewhere meanwhile.
   */
  private focusActivity(index: number | null): void {
    const active = document.activeElement;
    if (active !== null && active !== document.body) return;
    const choice =
      index === null
        ? $<HTMLSelectElement>("track-activity")
        : document.querySelector<HTMLSelectElement>(`#tab-sections select[data-index="${index}"]`);
    if (choice && visible(choice) && !choice.disabled) choice.focus({ preventScroll: true });
  }

  /** Stores a name; what the page knows of the tour is patched by id. */
  private async storeName(id: string, name: string): Promise<void> {
    try {
      await api.trackRename(id, name);
    } catch (e) {
      this.host.showError(e);
      throw e;
    }
    // A list read or a load that began before does not know it: they are made again.
    this.reads.changed();
    this.replaced += 1;
    for (const record of [
      this.item(id)?.record,
      this.detail?.record.id === id ? this.detail.record : undefined,
      this.details.get(id)?.record,
    ]) {
      if (record) record.name = name;
    }
    this.renderList();
    for (const handler of this.renameHandlers) handler();
    this.refresh().catch((e) => this.host.showError(e));
  }

  /** The newest rename of a tour failed: what is in the field stays, and counts as typed again. */
  private renameFailed(id: string, name: string): void {
    if (this.nameOf === id && $<HTMLInputElement>("track-name").value.trim() === name) this.typed = true;
  }

  /**
   * Selects a tour (`null`: none), shows its details and fits the map to it.
   * Until they are loaded no tour is shown: what the user does must not go to
   * the tour shown before.
   */
  async select(id: string | null): Promise<void> {
    const shown = this.detail?.record.id;
    // A name typed and not left yet belongs to the tour shown until now, unless that is gone.
    if (shown !== undefined && shown !== id && this.knows(shown)) void this.commitName();
    const request = ++this.request;
    this.selectedId = id;
    this.lastSelected = id ?? this.lastSelected;
    this.section = null;
    this.view.highlightSection(null);
    this.renderList();
    if (this.detail?.record.id !== id) this.setDetail(null);
    if (id === null) {
      await this.showOnMap();
      return;
    }
    let detail: TrackDetail;
    const load = ++this.loads;
    try {
      detail = await this.load(id);
    } catch (e) {
      if (request === this.request) await this.select(null);
      // Gone by now is no error, e.g. an unconfirmed flight that an answer joined with another one.
      await this.refresh().catch(() => undefined);
      if (!this.knows(id)) return;
      throw e;
    }
    if (request !== this.request) return;
    // A load that began later may have been taken over already: it is newer.
    if (!this.take(id, load)) detail = this.details.get(id) ?? detail;
    this.details.set(id, detail);
    this.setDetail(detail);
    await this.showOnMap();
    if (request === this.request) this.view.fitLine(detail.line);
  }

  /**
   * Shows a tour as the selected one and tells the photos and notes at once.
   * Another tour opens with its first tab, and the menu of the one before
   * closes.
   */
  private setDetail(detail: TrackDetail | null): void {
    if (detail?.record.id !== this.detail?.record.id) {
      closeMenu($("track-more"));
      if (detail) this.tab = FIRST_TAB[isFlight(detail.record) ? "flight" : "tour"];
    }
    this.detail = detail;
    this.renderDetail();
    this.notify();
    // After the filmstrip heard of the tour: it counts what it shows.
    this.showPhotoCount();
  }

  /** The number on the photos tab. */
  showPhotoCount(): void {
    const photos = this.countPhotos();
    $("tab-button-photos").textContent = photos > 0 ? t("tours.tab.photos_count", { count: photos }) : t("tours.tab.photos");
  }

  /** Where the photos tab gets its number from: the photos the filmstrip and the grid show. */
  countPhotosWith(count: () => number): void {
    this.countPhotos = count;
  }

  /** Loads the selected tour again, e.g. after its photos or notes changed. */
  async reload(): Promise<void> {
    if (!this.selectedId) return;
    const id = this.selectedId;
    const load = ++this.loads;
    const detail = await this.load(id);
    // Also if a load that began later was taken over already: it is newer.
    if (id !== this.selectedId || !this.take(id, load)) return;
    this.details.set(id, detail);
    this.setDetail(detail);
    await this.showOnMap();
  }

  /** Whether the load `load` of a tour is the newest one so far; then it is the one taken over. */
  private take(id: string, load: number): boolean {
    if (load < (this.taken.get(id) ?? 0)) return false;
    this.taken.set(id, load);
    return true;
  }

  /** The open tour and the ticked ones on the map with it, without flights. */
  private toursForBook(): string[] {
    return this.items
      .filter((item) => this.isOnMap(item) && !isFlight(item.record))
      .map((item) => item.record.id);
  }

  /** The tour as the list has it, whatever the filters hide. */
  item(id: string): TourItem | null {
    return this.items.find(({ record }) => record.id === id) ?? null;
  }

  /** Whether the list has the tour, whatever the filters hide. */
  knows(id: string): boolean {
    return this.item(id) !== null;
  }

  private isTour(id: string): boolean {
    const item = this.item(id);
    return item !== null && !isFlight(item.record);
  }

  /** The title of a tour as the list shows it. */
  titleOfItem(item: TourItem): string {
    const { record, flight } = item;
    if (record.name !== null) return record.name;
    if (!isFlight(record)) return t("tracks.unnamed", { date: dateTime(beginOf(item)) });
    return flight?.takeoff_site?.trim() || t("flights.unnamed", { date: day(beginOf(item)) });
  }

  /** The title of a tour as the list shows it, if the list has it. */
  titleOf(id: string): string | null {
    const item = this.item(id);
    return item ? this.titleOfItem(item) : null;
  }

  /** What the list has, or would have, of this tour. */
  private itemOf({ record, flight }: TrackDetail): TourItem {
    const listed = this.item(record.id);
    return {
      record,
      activities: listed?.activities ?? [record.activity],
      flight: flight?.entry ?? listed?.flight ?? null,
    };
  }

  /** The flights before the log, as far as known. */
  startValue(): StartValue {
    return this.start;
  }

  /** The flights before the log were stored. */
  async startValueStored(value: StartValue): Promise<void> {
    // A list read that began before does not know it.
    this.reads.changed();
    this.start = value;
    this.renderList();
    await this.refresh();
  }

  /** The flights that may disappear with an answer, as they turn out to be other ones. */
  unconfirmed(): Set<string> {
    return new Set(this.items.filter(({ flight }) => flight?.confirmed === false).map(({ record }) => record.id));
  }

  /**
   * An answer was stored: its recording is in `flight` now, which is loaded
   * again if it is on the map. It is selected if the selected tour is gone,
   * that is one of those unconfirmed `before` the answer.
   */
  async answered(flight: string, before: Set<string>): Promise<void> {
    this.reads.changed();
    await this.refresh();
    const last = this.lastSelected;
    if (this.selectedId === null && last !== null && before.has(last) && !this.knows(last)) {
      this.details.delete(flight);
      await this.select(flight);
    } else {
      await this.loadAllAgain(flight);
    }
  }

  /**
   * A flight was changed in the core, and maybe others with it: the list, the
   * flight and the one open are read again, whatever goes wrong with one of them.
   */
  async flightChanged(id: string): Promise<void> {
    this.reads.changed();
    const [list] = await Promise.allSettled([this.refresh()]);
    await this.loadAllAgain(id);
    if (list.status === "rejected") throw list.reason;
  }

  /** A change of a flight was stored; what the page knows of it is patched, as older loads do not know it. */
  flightStored(id: string, change: FlightChange): void {
    this.reads.changed();
    this.replaced += 1;
    // Usually the same, see `replaceMedia`.
    for (const detail of [this.details.get(id), this.detail?.record.id === id ? this.detail : null]) {
      const flight = detail?.flight;
      if (!flight) continue;
      if (change.field === "hand") flight.hand = change.value;
      else if (change.field === "launch") flight.fields.launch = change.value;
      else flight.fields[change.field] = change.value === "" ? null : change.value;
    }
    // The pilot is named under the name.
    if (this.detail?.record.id === id) this.renderHead();
  }

  /** A flight was added: it is shown and selected, whatever the filters hide. */
  async flightAdded(id: string): Promise<void> {
    this.reads.changed();
    const [list] = await Promise.allSettled([this.refresh()]);
    if (this.knows(id)) this.reveal(id);
    await this.select(id);
    if (this.selectedId === id) this.showTab("logbook");
    if (list.status === "rejected") throw list.reason;
  }

  /**
   * A tour was received or changed by a device. The list is read again. The
   * tour is loaded again only if it is on the map: then the selected tour shows
   * its new photos, notes and track, and a ticked tour its new line. Nothing
   * moves (map, selection, section, open photo, text being typed); only
   * choosing a tour fits the map. A tour that is gone by now is no error.
   */
  async received(id: string): Promise<void> {
    await this.refresh();
    await this.loadAgain(id);
  }

  /** Shows a notice. If it comes during an import, the summary, which replaces it, has it as well. */
  notice(text: string): void {
    if (this.importsLeft > 0) this.summary.push(text);
    this.host.showNotice(text);
  }

  /** Like `loadAgain`, for this tour and the selected one. */
  private async loadAllAgain(id: string): Promise<void> {
    const ids = new Set([id, this.selectedId ?? id]);
    const loads = await Promise.allSettled([...ids].map((one) => this.loadAgain(one)));
    for (const load of loads) if (load.status === "rejected") throw load.reason;
  }

  /** Loads a tour again if it is on the map, see `received`. */
  private async loadAgain(id: string): Promise<void> {
    if (!this.shows(id)) {
      // Whatever was loaded of it before is out of date.
      this.details.delete(id);
      return;
    }
    const load = ++this.loads;
    let detail: TrackDetail;
    try {
      detail = await this.load(id);
    } catch (e) {
      // Whatever is cached of it is out of date, and the tour may be deleted meanwhile: the list is up to date then.
      this.details.delete(id);
      await this.refresh();
      if (!this.knows(id)) return;
      throw e;
    }
    // The user may have chosen another tour or deleted this one: what was loaded
    // of it before is out of date all the same, and a later tick must load it.
    if (!this.shows(id)) {
      this.details.delete(id);
      return;
    }
    // Loaded newer by someone else: that one is kept.
    if (!this.take(id, load)) return;
    this.details.set(id, detail);
    if (this.selectedId === id) {
      this.keepSection(detail);
      this.setDetail(detail);
    }
    await this.showOnMap();
  }

  /** Whether the tour exists and is on the map. */
  private shows(id: string): boolean {
    const item = this.item(id);
    return item !== null && this.isOnMap(item);
  }

  /** The selected tour always is, the ticked ones only if the filters do not hide them. */
  private isOnMap(item: TourItem): boolean {
    const { id } = item.record;
    return id === this.selectedId || (this.ticked.has(id) && this.fits(item));
  }

  /** The marked section stays if the tour still has it, marked in the tour's new line. */
  private keepSection(detail: TrackDetail): void {
    if (this.section === null) return;
    const line = detail.sections.some((section) => section.index === this.section)
      ? detail.line[this.section]
      : undefined;
    if (!line) this.section = null;
    this.view.highlightSection(line ?? null);
  }

  /** Asks for a file name and saves the original of the chosen recording. */
  private async exportIgc({ record: { id }, flight }: TrackDetail): Promise<void> {
    const recording = flight?.recordings.find(({ active }) => active);
    const defaultPath = igcName(recording?.label ?? null, this.titleOf(id) ?? "");
    const path = this.autoSave
      ? this.autoSave(defaultPath)
      : await save({ defaultPath, filters: [{ name: t("dialog.igc"), extensions: ["igc"] }] });
    if (!path) return;
    await api.flightExportIgc(id, path);
    this.host.showMessage(t("tracks.exported", { path }));
  }

  /** Whether the tour is being deleted, also while the user is asked. */
  isDeleting(id: string): boolean {
    return this.deleting.has(id);
  }

  /** Deletes the tour shown now, after asking; only once at a time. */
  private async deleteShown(): Promise<void> {
    const shown = this.detail;
    if (!shown || this.deleting.has(shown.record.id)) return;
    const { id } = shown.record;
    this.deleting.add(id);
    try {
      // A flight may have more recordings by now.
      await this.deleteTour(isFlight(shown.record) ? await this.load(id) : shown);
    } catch (e) {
      // Gone already, e.g. joined with another flight, is no error.
      if (!isCommandError(e) || e.code !== "not_found") throw e;
      await this.refresh();
    } finally {
      this.deleting.delete(id);
    }
  }

  private async deleteTour(detail: TrackDetail): Promise<void> {
    const { id } = detail.record;
    const photos = detail.media.filter((media) => media.record.kind === "photo").length;
    const originals = detail.flight?.recordings.length ?? 0;
    const question = t(isFlight(detail.record) ? "flights.delete.confirm" : "tours.delete.confirm", {
      name: this.titleOfItem(this.itemOf(detail)),
      photos: amount("photos", photos),
      notes: amount("notes", detail.media.length - photos),
    });
    const more = originals > 0 ? ` ${t("flights.delete.originals", { originals: amount("originals", originals) })}` : "";
    // With an account, the deletion goes to the server and from there to Sky.
    const everywhere = this.syncing && isFlight(detail.record) ? ` ${t("flights.delete.everywhere")}` : "";
    if (!(await this.confirm(question + more + everywhere))) return;
    for (const handler of this.deleteHandlers) if (!(await handler.before(id))) return;
    await api.trackDelete(id);
    // Gone from the list at once, also if reading it again fails.
    this.reads.changed();
    this.items = this.items.filter(({ record }) => record.id !== id);
    this.untick(id);
    this.details.delete(id);
    this.names.forget(id);
    if (this.nameOf === id) this.typed = false;
    // The handlers first: they drop what was typed for the deleted tour, which selecting nothing would save.
    for (const handler of this.deleteHandlers) handler.after(id);
    if (this.selectedId === id) await this.select(null);
    this.renderList();
    // Takes the selection away, unless another tour was selected meanwhile.
    await this.refresh();
  }

  /**
   * Takes over a photo or note as the core returned it after a change, without
   * loading the whole tour again. Nothing is notified: the caller shows it.
   */
  replaceMedia(media: MediaDetail): void {
    this.replaced += 1;
    // Usually the same, but not if the tour was loaded for the map meanwhile.
    for (const detail of [this.details.get(media.record.track_id), this.detail]) {
      const index = detail?.media.findIndex((other) => other.record.id === media.record.id) ?? -1;
      if (detail && index >= 0) detail.media[index] = media;
    }
  }

  /** The details from the core, loaded again if a medium changed meanwhile: they may still hold the old one. */
  private async load(id: string): Promise<TrackDetail> {
    for (;;) {
      const replaced = this.replaced;
      const detail = await api.trackDetail(id);
      if (replaced === this.replaced) return detail;
    }
  }

  /**
   * Imports files by their extension: tour packages from Trail, GPX files as
   * new tours, IGC files as flights, photos into the tour imported with them, else into the one shown
   * now. A file that fails does not stop the others. The button, drag and drop
   * and the self-test all come here. An import started while another one runs
   * waits for it; their summaries are shown together. An import belongs to the
   * account it was started in, and ends with it.
   */
  importPaths(paths: string[]): Promise<void> {
    const shown = this.detail && { id: this.detail.record.id, item: this.itemOf(this.detail) };
    const account = this.account;
    if (this.importsLeft === 0) this.summary = [];
    this.importsLeft += 1;
    const run = this.imports
      .then(() => this.importNow(paths, shown, account))
      .finally(() => {
        this.importsLeft -= 1;
      });
    this.imports = run.catch(() => undefined);
    return run;
  }

  private async importNow(paths: string[], shown: PhotoTarget | null, account: string | null): Promise<void> {
    const moved = () => this.account !== account;
    const result: ImportResult = {
      account,
      run: new ImportRun({
        moved,
        failed: (path, e) => {
          result.failed.push(path);
          result.reasons.push(this.host.describeError(e));
        },
        // The summary of an import before this one stays in sight.
        tell: (progress) => this.importLine.tell([...this.summary, progress].join(" · ")),
      }),
      tour: null,
      changed: new Set(),
      // Not `api.trackImportGpx` itself: a self-test may put another one in its place.
      gpx: new GpxFiles({ take: (...file) => api.trackImportGpx(...file, account), activity: () => this.host.gpxActivity() }),
      flights: { imported: 0, known: 0, waiting: 0 },
      media: null,
      skipped: [],
      homeless: [],
      failed: [],
      reasons: [],
    };
    const tourFiles = paths.filter((path) => ["zip", "gpx", "igc"].includes(extension(path)));
    const photos = paths.filter((path) => PHOTO_EXTENSIONS.includes(extension(path)));
    const unsupported = paths.filter((path) => !tourFiles.includes(path) && !photos.includes(path));
    await result.run.each(tourFiles, async (path) => {
      if (extension(path) === "zip") await this.importPackage(path, result);
      else if (extension(path) === "igc") await this.importFlight(path, result);
      else await this.importGpx(path, "default", result);
    });
    await this.askForDeleted(result);
    // Photos meant for a tour of this import must not end up in another one.
    const target = tourFiles.length > 0 ? result.tour : shown;
    if (photos.length > 0 && result.run.goesOn(photos.length)) {
      if (target) await this.addPhotos(photos, target, result);
      else result.homeless = photos;
    }
    if (result.run.stopped || moved()) return this.tellStopped(result);

    const lines = this.importCounts(result);
    if (result.failed.length > 0) lines.push(aboutFiles("tours.import.failed", result.failed));
    // With more than one, the names have to do; the log has every reason.
    if (result.reasons.length === 1) lines.push(result.reasons[0]!);
    if (result.skipped.length > 0) lines.push(aboutFiles("tours.import.skipped", result.skipped));
    if (result.homeless.length > 0) {
      lines.push(t(tourFiles.length > 0 ? "tours.import.no_tour" : "tours.no_selection"));
      lines.push(aboutFiles("tours.import.skipped", result.homeless));
    }
    if (unsupported.length > 0) lines.push(aboutFiles("tours.import.unsupported", unsupported));
    try {
      for (const id of result.changed) this.details.delete(id);
      // Once for all files, as it looks at every tour. Nothing waits for it.
      if (tourFiles.some((path) => extension(path) === "gpx")) {
        api.refreshTourValues().catch((e) => this.host.describeError(e));
      }
      await this.refresh();
      if (moved()) return this.tellStopped(result);
      const open = result.tour?.id ?? result.gpx.lastKnown;
      if (open) {
        this.reveal(open);
        await this.select(open);
      } else if (this.selectedId && (target?.id === this.selectedId || result.changed.has(this.selectedId))) {
        await this.reload();
      }
    } catch (e) {
      lines.push(this.host.describeError(e));
    }
    if (moved()) return this.tellStopped(result);
    this.summary.push(...lines);
    this.importLine.show(this.summary.join(" · "));
  }

  /** What an import brought, in numbers. */
  private importCounts(result: ImportResult): string[] {
    const lines = result.gpx.lines();
    const { imported, known, waiting } = result.flights;
    if (imported > 0) lines.push(t("flights.import.imported", { flights: amount("flights", imported) }));
    if (known > 0) lines.push(t("flights.import.known", { flights: amount("flights", known) }));
    if (waiting > 0) lines.push(t(`flights.import.waiting.${waiting === 1 ? "one" : "many"}`, { count: waiting }));
    if (result.media !== null) lines.push(t("tours.import.added", { count: result.media }));
    return lines;
  }

  /**
   * The summary of an import whose account is no longer open: only numbers, no
   * name of a file, and none of its tours is opened. The page clears its
   * messages when it hears of the change, so this waits for that.
   */
  private async tellStopped(result: ImportResult): Promise<void> {
    for (let waited = 0; this.account === result.account && waited < ACCOUNT_WAIT_MS; waited += ACCOUNT_POLL_MS) {
      await new Promise((resolve) => setTimeout(resolve, ACCOUNT_POLL_MS));
    }
    const { failed, skipped, homeless } = result;
    const lines = [
      ...this.importCounts(result),
      ...stoppedLines({ left: result.run.left, failed: failed.length, skipped: skipped.length + homeless.length }),
    ];
    if (lines.length === 0) return;
    this.summary.push(...lines);
    const text = this.summary.join(" · ");
    if (!this.host.tellAtSignIn(text)) this.importLine.show(text);
  }

  private async addPhotos(photos: string[], target: PhotoTarget, result: ImportResult): Promise<void> {
    result.media ??= 0;
    try {
      const item = target.item ?? this.itemOf(await this.load(target.id));
      const offset = -new Date(beginOf(item)).getTimezoneOffset();
      const { added, failed } = await api.tourAddPhotos(target.id, photos, offset, result.account);
      result.media += added.length;
      result.failed.push(...failed);
      result.changed.add(target.id);
    } catch (e) {
      if (result.run.refused(e, photos.length)) {
        result.media ||= null;
        return;
      }
      result.failed.push(...photos);
      result.reasons.push(this.host.describeError(e));
    }
  }

  /** Imports a tour package. What its first step did counts even if the second one fails. */
  private async importPackage(path: string, result: ImportResult): Promise<void> {
    const take = (step: TourImport) => {
      if (step.kind === "deleted") return;
      result.tour = { id: step.track.id, item: tourItem(step.track) };
      result.changed.add(step.track.id);
      result.media = (result.media ?? 0) + step.added;
    };
    const first = await api.tourImport(path, "default", result.account);
    take(first);
    let mode: ImportMode | null = null;
    if (first.kind === "deleted") {
      if (!(await this.confirm(t("tours.import.deleted", { name: first.name ?? fileName(path) })))) return;
      mode = "recreate";
    } else if (first.kind === "merged" && first.track_changed && (await this.confirm(t("tours.import.changed")))) {
      mode = "replace_track";
    }
    if (mode) take(await api.tourImport(path, mode, result.account));
  }

  /** Imports what of a GPX file is not there yet; `recreate` also makes its deleted tours again. */
  private async importGpx(path: string, mode: "default" | "recreate", result: ImportResult): Promise<void> {
    const made = await result.gpx.take(path, mode);
    const [first] = made;
    if (first) result.tour = { id: first.id, item: tourItem(first) };
    // One made again has the id it had.
    for (const { id } of made) result.changed.add(id);
  }

  /** Asks once whether the tours from GPX files that were deleted in Base are to come back. */
  private async askForDeleted(result: ImportResult): Promise<void> {
    const question = result.gpx.question();
    if (question === null) return;
    const files = result.gpx.counts.deleted;
    if (!result.run.goesOn(files.length)) return;
    // The new tours are in the list while the user thinks; a failure shows at the end, when it is read again.
    await this.refresh().catch(() => undefined);
    try {
      if (await this.confirm(question)) await result.run.each(files, (path) => this.importGpx(path, "recreate", result));
      else result.skipped.push(...files);
    } catch (e) {
      // Nobody could be asked; what was imported is shown all the same.
      result.skipped.push(...files);
      result.reasons.push(this.host.describeError(e));
    }
  }

  /** Imports an IGC file; asks if its flight was deleted in Base. */
  private async importFlight(path: string, result: ImportResult): Promise<void> {
    let done = await api.flightImport(path, "default", result.account);
    if (done.kind === "deleted") {
      if (await this.confirm(t("flights.import.deleted", { date: day(done.start_ms) }))) {
        done = await api.flightImport(path, "recreate", result.account);
      }
      if (done.kind === "deleted") {
        result.skipped.push(path);
        return;
      }
    }
    result.flights[done.kind] += 1;
    // Each file can change other flights, too, e.g. complete one whose original was missing.
    for (const { record } of this.items) if (isFlight(record)) result.changed.add(record.id);
    if (done.kind === "imported") result.tour = { id: done.flight, item: null };
  }

  /** Asks a yes/no question; the self-test answers through `autoConfirm`. */
  confirm(question: string): Promise<boolean> {
    if (this.autoConfirm) return Promise.resolve(this.autoConfirm(question));
    return this.host.confirm(question);
  }

  /** Runs a user action and reports failures in the message line. */
  private action(run: () => Promise<void>): () => void {
    return () => {
      this.host.showMessage("");
      run().catch((e) => this.host.showError(e));
    };
  }

  private notify(): void {
    for (const listener of this.listeners) listener(this.detail);
  }

  /** The colour of a tour on the map; `null` if it is neither selected nor ticked. */
  private colorOf(id: string): string | null {
    return id === this.selectedId ? SELECTED_TOUR_COLOR : (this.colors.get(id) ?? null);
  }

  /**
   * Draws the selected tour and the ticked ones that fit the filters; loads
   * details it does not have yet. If it is called again meanwhile, that call
   * draws instead. A damaged one does not keep the others from being drawn:
   * its tick is taken away, and the error comes at the end.
   */
  private async showOnMap(): Promise<void> {
    const request = ++this.drawing;
    const shown = this.items.filter((item) => this.isOnMap(item)).map(({ record }) => record.id);
    const failures: unknown[] = [];
    for (const id of shown) {
      if (this.details.has(id)) continue;
      let detail: TrackDetail | null = null;
      try {
        detail = await this.load(id);
      } catch (e) {
        if (request === this.drawing) {
          failures.push(e);
          this.untick(id);
        }
      }
      if (request !== this.drawing) return;
      // Absent still: one that was set meanwhile is not older than this one.
      if (detail && !this.details.has(id)) this.details.set(id, detail);
    }
    this.view.setTours(
      shown.flatMap((id) => {
        const line = this.details.get(id)?.line;
        // No colour: deselected or unticked while other tours were loaded.
        const color = this.colorOf(id);
        return line && color !== null ? [{ id, color, selected: id === this.selectedId, line }] : [];
      }),
    );
    const details = shown.flatMap((id) => this.details.get(id) ?? []);
    for (const listener of this.shownListeners) listener(details);
    if (failures.length > 0) {
      this.renderList();
      throw failures[0];
    }
  }

  /** The list and the total, with the filters as they are. */
  private renderList(): void {
    this.renderTotal();
    this.sportsForm.follow();
    const list = $("track-list");
    // A new list must not move what the user is on: the place in it and the row or tick that has the focus.
    const scroll = list.scrollTop;
    const focus = document.activeElement;
    const tick = focus instanceof HTMLInputElement;
    const focused = focus instanceof HTMLElement && list.contains(focus) ? (focus.closest("li")?.dataset.id ?? null) : null;
    this.fillList(list);
    list.scrollTop = scroll;
    if (focused === null) return;
    for (const item of list.querySelectorAll<HTMLElement>("li[data-id]")) {
      if (item.dataset.id === focused) (tick ? item.querySelector("input") : item)?.focus({ preventScroll: true });
    }
  }

  private fillList(list: HTMLElement): void {
    const items = this.items.filter((item) => item.record.id === this.selectedId || this.fits(item));
    if (items.length === 0) {
      const empty = document.createElement("li");
      empty.className = "empty";
      empty.textContent = t(this.items.length === 0 ? "tracks.empty" : "tours.none_match");
      list.replaceChildren(empty);
      return;
    }
    list.replaceChildren(
      ...items.map((item) => {
        const { id } = item.record;
        const selected = id === this.selectedId;
        const tick = this.hasBox(item) ? this.tick(id, selected) : undefined;
        const row = listRow({
          key: id,
          title: this.titleOfItem(item),
          facts: metaOf(item, beginOf(item)),
          // Without an account there are no states, and no tour or flight has a sign.
          sign: syncBadge(this.states[id]) ?? undefined,
          lead: tick,
          selected,
          onClick: () => this.openRow(id),
        });
        row.classList.toggle("no-track", tick === undefined);
        return row;
      }),
    );
  }

  /** A click on a tour in the list, or in "Touren prüfen". */
  private openRow(id: string): void {
    this.action(async () => {
      await this.select(id);
      this.focusOpen(id);
    })();
  }

  /** The tick of a tour in the list: whether it is shown on the map besides the open one. */
  private tick(id: string, selected: boolean): HTMLInputElement {
    const tick = document.createElement("input");
    tick.type = "checkbox";
    tick.title = t("tours.show");
    tick.setAttribute("aria-label", t("tours.show"));
    // The selected tour is always on the map.
    tick.checked = selected || this.ticked.has(id);
    tick.disabled = selected;
    tick.style.accentColor = this.colorOf(id) ?? "";
    tick.addEventListener("click", (e) => e.stopPropagation());
    tick.addEventListener(
      "change",
      this.action(async () => {
        if (tick.checked) {
          this.ticked.add(id);
          this.colors.add(id);
        } else {
          this.untick(id);
        }
        tick.style.accentColor = this.colorOf(id) ?? "";
        this.sportsForm.follow();
        await this.showOnMap();
      }),
    );
    return tick;
  }

  /** The total of the flights in the chosen period, whichever tour is open. */
  private renderTotal(): void {
    $("flight-total").hidden = this.kind !== "flight";
    const { flights, seconds, atLeast, before } = totals(this.items, this.period, localDay(Date.now()), this.start);
    $("flight-total-text").textContent = t(atLeast ? "flights.total.at_least" : "flights.total", {
      flights: amount("flights", flights),
      time: hours(seconds),
    });
    $("flight-total-before").hidden = before === null;
    if (!before) return;
    $("flight-total-before").textContent = t(before.minutes === null ? "flights.before.no_time" : "flights.before", {
      flights: amount("flights", before.flights),
      time: hours((before.minutes ?? 0) * 60),
    });
  }

  private renderDetail(): void {
    const detail = this.detail;
    this.showOpen(detail !== null);
    this.renderControls();
    if (!detail) return;
    this.showName(this.itemOf(detail));
    this.renderHead();
    this.showTab(this.tab);
    const flight = isFlight(detail.record);
    // A flight has its values in the pane below the map.
    $("track-all").hidden = flight;
    $("track-stats").hidden = flight;
    $("track-dem-hint").hidden = flight;
    const rows = detail.record.stats ? statsRows(detail.record.stats) : [];
    const dem = detail.dem_stats;
    if (dem) {
      rows.push(
        ["stats.ascent_dem", elevation(dem.ascent_m)],
        ["stats.descent_dem", elevation(dem.descent_m)],
        ["stats.elevation_dem", `${elevation(dem.min_ele_m)} / ${elevation(dem.max_ele_m)}`],
      );
    }
    renderRows($("track-stats"), rows);
    $("track-dem-hint").textContent = dem ? t("tracks.dem_hint") : "";
    this.renderEnergy(detail);
    this.renderSections(detail);
    this.showActivityChoices();
  }

  /**
   * The list, or in its place "Touren prüfen" or the open tour, which covers
   * both. The list is where it was when it went.
   */
  private showOpen(open: boolean): void {
    const [list, rows, back] = [$("tours"), $("track-list"), $("track-back")];
    const away = open || this.check.isOpen();
    const label = t(this.check.isOpen() ? "tours.back.check" : "tours.back.label");
    back.title = label;
    back.setAttribute("aria-label", label);
    $("track-detail").hidden = !open;
    this.check.cover(open);
    if (list.hidden === away) return;
    if (away) this.listScroll = rows.scrollTop;
    list.hidden = away;
    if (!away) rows.scrollTop = this.listScroll;
  }

  /** What the open tour is, when it was and who was there, and its four tiles. */
  private renderHead(): void {
    const detail = this.detail;
    if (!detail) return;
    const flight = isFlight(detail.record);
    // For a flight the pilot of the logbook, else whoever is signed in.
    const person = flight ? detail.flight?.fields.pilot?.trim() || null : this.person;
    // A tour has its sport in the choice in front of this line.
    const parts = [...(flight ? [t("activity.flight")] : []), day(beginOf(this.itemOf(detail)))];
    if (person) parts.push(person);
    $("track-subtitle").textContent = parts.join(" · ");
    this.showOrigin();
    this.showActivityChoices();
    renderTiles($("track-tiles"), flight ? flightTiles(detail) : tourTiles(detail.record.stats));
  }

  /**
   * Flights are exported as the original of their recording, if there is one,
   * and an unconfirmed one keeps its name; only the newest list knows that.
   */
  private renderControls(): void {
    if (!this.detail) return;
    const { record, flight } = this.detail;
    const entry = this.item(record.id)?.flight;
    $("track-export").hidden = isFlight(record) && !(flight && entry?.has_track);
    $("track-export").textContent = t(isFlight(record) ? "flights.export" : "tracks.export");
    $("track-send").hidden = isFlight(record);
    // Without a button the footer would be a lone line.
    document.querySelector<HTMLElement>(".tour-foot")!.hidden = $("track-export").hidden && $("track-send").hidden;
    $<HTMLInputElement>("track-name").disabled = entry?.confirmed === false;
  }

  /**
   * Puts the name in the name field: the one asked for last if a rename is not
   * done, else the title. Text the user typed for this tour stays.
   */
  private showName(item: TourItem): void {
    const { record } = item;
    const field = $<HTMLInputElement>("track-name");
    this.names.known(record.id, record.name);
    if (this.nameOf === record.id && this.typed) return;
    this.nameOf = record.id;
    this.typed = false;
    const title = this.names.pendingName(record.id) ?? this.titleOfItem(item);
    if (field.value !== title) field.value = title;
  }

  /**
   * "Energie" and "Zusatzgewicht" under "Alle Werte": the line of the energy
   * (or the way to the body data), and the extra load where the tour asks for
   * one. What the user typed for this tour stays in the field.
   */
  private renderEnergy(detail: TrackDetail): void {
    const { energy, record } = detail;
    const line = isFlight(record) ? null : energyLine(energy, bodyWords());
    $("energy-row").hidden = line === null;
    const missing = energy.status === "no_body";
    $("energy-main").hidden = missing;
    $("energy-main").textContent = missing ? "" : (line?.main ?? "");
    $("energy-body").hidden = !missing;
    $("energy-sub").textContent = line?.sub ?? "";
    $("energy-sub").hidden = !line?.sub;
    const asks = !isFlight(record) && energy.asks_load;
    $("energy-load-row").hidden = !asks;
    if (this.loadOf === record.id && this.loadTyped) return;
    this.loadOf = record.id;
    this.loadTyped = false;
    this.showLoadError(null);
    const field = $<HTMLInputElement>("energy-load");
    const shown = record.extra_load_g ? kgText(record.extra_load_g / 1000) : "";
    if (field.value !== shown) field.value = shown;
  }

  /** The error of the extra load under its field, which is marked invalid; `null` takes both back. */
  private showLoadError(text: string | null): void {
    const field = $<HTMLInputElement>("energy-load");
    const error = $("energy-load-error");
    error.textContent = text ?? "";
    error.hidden = text === null;
    if (text === null) {
      field.removeAttribute("aria-invalid");
      field.setAttribute("aria-describedby", "energy-load-hint");
    } else {
      field.setAttribute("aria-invalid", "true");
      field.setAttribute("aria-describedby", "energy-load-hint energy-load-error");
    }
  }

  /**
   * Stores the extra load typed for the tour of the field. Something that is
   * no weight from 0 to 100 kg stays in the field with the error under it.
   */
  private async commitLoad(): Promise<void> {
    const id = this.loadOf;
    if (id === null || !this.loadTyped) return;
    const grams = loadGrams($<HTMLInputElement>("energy-load").value);
    if (grams === "invalid") {
      this.showLoadError(t("error.body_extra_load"));
      return;
    }
    this.showLoadError(null);
    // What the field was filled from: the tour shown, else what is loaded of it; unknown, it is stored.
    const known = this.detail?.record.id === id ? this.detail : this.details.get(id);
    // 0 is none, as the core keeps it.
    const wanted = grams === 0 ? null : grams;
    if (known !== undefined && wanted === (known.record.extra_load_g ?? null)) {
      this.loadTyped = false;
      if (this.detail?.record.id === id) this.renderEnergy(this.detail);
      return;
    }
    if (this.storingLoad?.id === id && this.storingLoad.grams === wanted) return;
    const epoch = this.accountEpoch;
    const storing = { id, grams: wanted };
    this.storingLoad = storing;
    try {
      const detail = await api.trackSetExtraLoad(id, wanted);
      if (epoch !== this.accountEpoch) return;
      // Typed again meanwhile: that stays in the field and is stored next.
      const field = $<HTMLInputElement>("energy-load").value;
      if (this.loadOf === id && loadGrams(field) === grams) this.loadTyped = false;
      this.loadChanged(detail);
    } catch (e) {
      if (epoch !== this.accountEpoch) return;
      if (bodyErrorCode(e) === "body_extra_load" && this.loadOf === id) this.showLoadError(t("error.body_extra_load"));
      else this.host.showError(e);
    } finally {
      if (this.storingLoad === storing) this.storingLoad = null;
    }
  }

  /** Takes over the tour as the core returned it after its extra load changed. */
  private loadChanged(detail: TrackDetail): void {
    const { id } = detail.record;
    // A list read or a load that began before does not know it.
    this.reads.changed();
    this.replaced += 1;
    const item = this.item(id);
    if (item) item.record = detail.record;
    if (this.take(id, ++this.loads)) {
      this.details.set(id, detail);
      if (this.selectedId === id) this.setDetail(detail);
    }
  }

  /**
   * Reads every tour loaded again: their energy follows the body data and the
   * values computed in the background (a tour waiting with "wird berechnet").
   */
  async reloadLoaded(): Promise<void> {
    const loads = await Promise.allSettled([...this.details.keys()].map((id) => this.loadAgain(id)));
    for (const load of loads) if (load.status === "rejected") throw load.reason;
  }

  /** The sections, each with the choice of its sport; rests only named. */
  private renderSections(detail: TrackDetail): void {
    const list = $("tab-sections");
    const focus = document.activeElement;
    const focused = focus instanceof HTMLSelectElement && list.contains(focus) ? focus.dataset.index : undefined;
    list.replaceChildren(
      ...detail.sections.map((section, position) => {
        const rest = section.reason === "rest";
        const item = document.createElement("li");
        item.dataset.index = String(section.index);
        item.classList.toggle("selected", section.index === this.section);
        const name = rest ? document.createElement("span") : this.sectionChoice(detail.record.id, section);
        name.className = "name";
        if (rest) name.textContent = t("tours.rest");
        const meta = document.createElement("span");
        meta.className = "meta";
        const parts: string[] = [];
        if (section.start_ms > 0) parts.push(`${clock(section.start_ms)}–${clock(section.end_ms)}`);
        parts.push(hours(section.stats.total_time_s));
        if (!rest) parts.push(distance(section.stats.distance_m));
        // The energy comes in the order of the sections of the tour.
        const energy = rest ? null : sectionEnergy(detail.energy.sections[position], bodyWords());
        if (energy !== null) parts.push(energy);
        meta.textContent = parts.join(" · ");
        item.append(name, meta);
        item.addEventListener("click", () => this.highlight(section.index));
        return item;
      }),
    );
    // A new list must not take the focus from the choice the user is on.
    if (focused !== undefined) {
      list.querySelector<HTMLSelectElement>(`select[data-index="${focused}"]`)?.focus({ preventScroll: true });
    }
  }

  /** The choice of the sport of a section, which `showActivityChoices` sets and locks. */
  private sectionChoice(id: string, section: SectionDetail): HTMLSelectElement {
    const choice = document.createElement("select");
    choice.autocomplete = "off";
    choice.dataset.index = String(section.index);
    choice.setAttribute("aria-label", t("tours.section_activity"));
    showSports(choice, section.activity, false);
    // Choosing marks no section on the map.
    choice.addEventListener("click", (e) => e.stopPropagation());
    choice.addEventListener("change", () => void this.changeActivity(id, section.index, choice.value as Activity));
    return choice;
  }

  /** Marks a section on the map; a second click on it takes the mark away. */
  private highlight(index: number): void {
    this.section = this.section === index ? null : index;
    const line = this.section === null ? null : (this.detail?.line[this.section] ?? null);
    this.view.highlightSection(line);
    for (const item of document.querySelectorAll<HTMLElement>("#tab-sections li")) {
      item.classList.toggle("selected", Number(item.dataset.index) === this.section);
    }
  }

  /** Shows this part of the selected tour; one that it has, if it does not have this one. */
  showTab(tab: TourTab): void {
    const kind = this.detail && (isFlight(this.detail.record) ? "flight" : "tour");
    const missing = { flight: "sections", tour: "logbook" } as const;
    this.tab = kind && tab === missing[kind] ? FIRST_TAB[kind] : tab;
    for (const button of document.querySelectorAll<HTMLButtonElement>("#track-detail .tabs [data-tab]")) {
      button.setAttribute("aria-selected", String(button.dataset.tab === this.tab));
      button.hidden = kind !== null && button.dataset.tab === missing[kind];
    }
    for (const other of TABS) $(`tab-${other}`).hidden = other !== this.tab;
  }
}
