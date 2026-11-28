/**
 * The "Touren" section: the list of tours, import of tour packages, GPX files
 * and photos, and the tours shown on the map.
 */
import { open, save } from "@tauri-apps/plugin-dialog";
import {
  api,
  isCommandError,
  type Activity,
  type ImportMode,
  type MediaDetail,
  type SectionDetail,
  type TourImport,
  type TrackDetail,
  type TrackRecord,
} from "./api";
import { dateTime, distance, elevation, hours, renderRows, statsRows } from "./format";
import { currentLocale, t } from "./i18n";
import type { MapView } from "./map";

/** Colours of the tours on the map, by their place in the list. */
export const TOUR_COLORS = ["#d6336c", "#1c7ed6", "#f08c00", "#7048e8", "#2f9e44", "#0c8599"];

/** What the panel needs from the page around it. */
export interface ToursHost {
  showMessage(text: string): void;
  showError(e: unknown): void;
  /** Asks a yes/no question. */
  confirm(text: string): Promise<boolean>;
  /** The activity for a GPX file that names none (chosen in the recording tools). */
  gpxActivity(): Activity;
}

export type TourTab = "notes" | "sections";

/** Image files that `importPaths` adds as photos to the selected tour. */
export const PHOTO_EXTENSIONS = ["jpg", "jpeg", "png", "heic", "heif", "webp"];

const $ = <T extends HTMLElement>(id: string): T => document.getElementById(id) as T;

const extension = (path: string) => path.split(/[\\/]/).pop()!.split(".").pop()!.toLowerCase();
const fileName = (path: string) => path.split(/[\\/]/).pop() ?? path;

/** Start time of a track for sorting and display. */
const startOf = (track: TrackRecord) => track.started_at_ms ?? track.created_at_ms;

export function trackTitle(track: TrackRecord): string {
  return track.name ?? t("tracks.unnamed", { date: dateTime(startOf(track)) });
}

function day(ms: number): string {
  return new Date(ms).toLocaleDateString(currentLocale(), { dateStyle: "medium" });
}

/** A time of day such as "10:12". */
export function clock(ms: number): string {
  return new Date(ms).toLocaleTimeString(currentLocale(), { hour: "2-digit", minute: "2-digit" });
}

export class ToursPanel {
  /** For the self-test only: answers questions instead of the dialog. */
  autoConfirm: ((question: string) => boolean) | null = null;

  private tracks: TrackRecord[] = [];
  private selectedId: string | null = null;
  private detail: TrackDetail | null = null;
  /** Tours ticked to be shown besides the selected one. */
  private readonly ticked = new Set<string>();
  /** Details (line, sections, media) of the shown tours, loaded once. */
  private readonly details = new Map<string, TrackDetail>();
  private section: number | null = null;
  private tab: TourTab = "notes";
  /** Counts selections so that a slow, older one does not overwrite a newer one. */
  private request = 0;
  /** Counts `replaceMedia` calls, see `load`. */
  private replaced = 0;
  private readonly listeners: ((detail: TrackDetail | null) => void)[] = [];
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
            { name: t("dialog.tour_files"), extensions: ["zip", "gpx", ...PHOTO_EXTENSIONS] },
          ],
        });
        if (picked) await this.importPaths(picked);
      }),
    );
    $("track-export").addEventListener(
      "click",
      this.action(async () => {
        if (!this.selectedId) return;
        const name = $<HTMLInputElement>("track-name").value.replace(/[^\p{L}\p{N} ._-]/gu, "_");
        const path = await save({ defaultPath: `${name}.gpx`, filters: [{ name: t("dialog.gpx"), extensions: ["gpx"] }] });
        if (!path) return;
        await api.trackExportGpx(this.selectedId, path);
        this.host.showMessage(t("tracks.exported", { path }));
      }),
    );
    $("track-delete").addEventListener(
      "click",
      this.action(async () => {
        if (!this.selectedId) return;
        await api.trackDelete(this.selectedId);
        await this.select(null);
        await this.refresh();
      }),
    );
    $<HTMLInputElement>("track-name").addEventListener(
      "change",
      this.action(async () => {
        const name = $<HTMLInputElement>("track-name").value.trim();
        if (!this.selectedId || name === "") return;
        await api.trackRename(this.selectedId, name);
        await this.refresh();
      }),
    );
    for (const button of document.querySelectorAll<HTMLButtonElement>("#track-detail .tabs [data-tab]")) {
      button.addEventListener("click", () => this.showTab(button.dataset.tab as TourTab));
    }
    this.showTab(this.tab);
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

  /** Index of the highlighted section of the selected tour. */
  selectedSection(): number | null {
    return this.section;
  }

  /** Reloads the list, e.g. after a recording or an import. */
  async refresh(): Promise<void> {
    this.tracks = (await api.tracksList())
      .filter((track) => track.state === "finished")
      .sort((a, b) => startOf(b) - startOf(a));
    const known = new Set(this.tracks.map((track) => track.id));
    for (const id of [...this.ticked]) {
      if (!known.has(id)) {
        this.ticked.delete(id);
        this.details.delete(id);
      }
    }
    if (this.selectedId && !known.has(this.selectedId)) await this.select(null);
    this.renderList();
    await this.showOnMap();
  }

  /** Selects a tour (`null`: none), shows its details and fits the map to it. */
  async select(id: string | null): Promise<void> {
    const request = ++this.request;
    this.selectedId = id;
    this.section = null;
    this.view.highlightSection(null);
    this.renderList();
    if (id === null) {
      this.detail = null;
      $("track-detail").hidden = true;
      await this.showOnMap();
      this.notify();
      return;
    }
    const detail = await this.load(id);
    if (request !== this.request) return;
    this.detail = detail;
    this.details.set(id, detail);
    this.renderDetail();
    await this.showOnMap();
    this.view.fitLine(detail.line);
    this.notify();
  }

  /** Loads the selected tour again, e.g. after its photos or notes changed. */
  async reload(): Promise<void> {
    if (!this.selectedId) return;
    const id = this.selectedId;
    const detail = await this.load(id);
    if (id !== this.selectedId) return;
    this.detail = detail;
    this.details.set(id, detail);
    this.renderDetail();
    await this.showOnMap();
    this.notify();
  }

  /**
   * Takes over a photo or note as the core returned it after a change, without
   * loading the whole tour again. Nothing is notified: the caller shows it.
   */
  replaceMedia(media: MediaDetail): void {
    this.replaced += 1;
    const known = this.details.get(media.record.track_id)?.media;
    const index = known?.findIndex((other) => other.record.id === media.record.id) ?? -1;
    if (known && index >= 0) known[index] = media;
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
   * new tours, photos into the selected tour. The button, drag and drop and the
   * self-test all come here.
   */
  async importPaths(paths: string[]): Promise<void> {
    const photos = paths.filter((path) => PHOTO_EXTENSIONS.includes(extension(path)));
    let last: string | null = null;
    for (const path of paths) {
      const ext = extension(path);
      if (ext === "zip") last = (await this.importPackage(path)) ?? last;
      else if (ext === "gpx") last = (await this.importGpx(path)) ?? last;
    }
    if (last) {
      await this.refresh();
      await this.select(last);
    }
    if (photos.length === 0) return;
    const track = this.detail?.record;
    if (!track) {
      this.host.showMessage(t("tours.no_selection"));
      return;
    }
    const offset = -new Date(startOf(track)).getTimezoneOffset();
    const added = await api.tourAddPhotos(track.id, photos, offset);
    this.host.showMessage(t("tours.import.added", { count: added.length }));
    await this.reload();
  }

  /** Imports a tour package; returns the tour to select, if any. */
  private async importPackage(path: string): Promise<string | null> {
    const first = await api.tourImport(path, "default");
    let mode: ImportMode | null = null;
    if (first.kind === "deleted") {
      if (!(await this.confirm(t("tours.import.deleted", { name: first.name ?? fileName(path) })))) return null;
      mode = "recreate";
    } else if (first.kind === "merged" && first.track_changed && (await this.confirm(t("tours.import.changed")))) {
      mode = "replace_track";
    }
    const result: TourImport = mode ? await api.tourImport(path, mode) : first;
    if (result.kind === "deleted") return null;
    // Media taken over by the first call are not new to the second.
    const added = (first.kind === "deleted" || result === first ? 0 : first.added) + result.added;
    this.host.showMessage(t("tours.import.added", { count: added }));
    return result.track.id;
  }

  /** Imports a GPX file as before: a file without activity takes the one chosen for recording. */
  private async importGpx(path: string): Promise<string | null> {
    let imported: TrackRecord[];
    try {
      imported = await api.trackImportGpx(path, null);
      this.host.showMessage(t("tracks.imported", { count: imported.length }));
    } catch (e) {
      if (!isCommandError(e) || e.code !== "activity_required") throw e;
      const activity = this.host.gpxActivity();
      imported = await api.trackImportGpx(path, activity);
      this.host.showMessage(t("tracks.imported_as", { activity: t(`activity.${activity}`) }));
    }
    return imported[0]?.id ?? null;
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

  private colorOf(id: string): string {
    const index = this.tracks.findIndex((track) => track.id === id);
    return TOUR_COLORS[Math.max(index, 0) % TOUR_COLORS.length]!;
  }

  /** Draws the selected and the ticked tours; loads details it does not have yet. */
  private async showOnMap(): Promise<void> {
    const shown = this.tracks.filter((track) => track.id === this.selectedId || this.ticked.has(track.id));
    for (const track of shown) {
      if (!this.details.has(track.id)) this.details.set(track.id, await this.load(track.id));
    }
    this.view.setTours(
      shown
        .filter((track) => this.details.has(track.id))
        .map((track) => ({ id: track.id, color: this.colorOf(track.id), line: this.details.get(track.id)!.line })),
    );
    const details = shown.flatMap((track) => this.details.get(track.id) ?? []);
    for (const listener of this.shownListeners) listener(details);
  }

  private renderList(): void {
    const list = $("track-list");
    if (this.tracks.length === 0) {
      const empty = document.createElement("li");
      empty.className = "empty";
      empty.textContent = t("tracks.empty");
      list.replaceChildren(empty);
      return;
    }
    list.replaceChildren(
      ...this.tracks.map((track) => {
        const selected = track.id === this.selectedId;
        const item = document.createElement("li");
        item.dataset.id = track.id;
        item.classList.toggle("selected", selected);
        const tick = document.createElement("input");
        tick.type = "checkbox";
        tick.title = t("tours.show");
        tick.setAttribute("aria-label", t("tours.show"));
        // The selected tour is always on the map.
        tick.checked = selected || this.ticked.has(track.id);
        tick.disabled = selected;
        tick.style.accentColor = this.colorOf(track.id);
        tick.addEventListener("click", (e) => e.stopPropagation());
        tick.addEventListener(
          "change",
          this.action(async () => {
            if (tick.checked) this.ticked.add(track.id);
            else this.ticked.delete(track.id);
            await this.showOnMap();
          }),
        );
        const title = document.createElement("span");
        title.className = "name";
        title.textContent = trackTitle(track);
        const meta = document.createElement("span");
        meta.className = "meta";
        meta.textContent = day(startOf(track));
        item.append(tick, title, meta);
        item.addEventListener("click", this.action(() => this.select(track.id)));
        return item;
      }),
    );
  }

  private renderDetail(): void {
    const detail = this.detail;
    $("track-detail").hidden = detail === null;
    if (!detail) return;
    $<HTMLInputElement>("track-name").value = trackTitle(detail.record);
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
    this.renderSections(detail.sections);
  }

  private renderSections(sections: SectionDetail[]): void {
    $("tab-sections").replaceChildren(
      ...sections.map((section) => {
        const rest = section.reason === "rest";
        const item = document.createElement("li");
        item.dataset.index = String(section.index);
        item.classList.toggle("selected", section.index === this.section);
        const name = document.createElement("span");
        name.className = "name";
        name.textContent = rest ? t("tours.rest") : t(`activity.${section.activity}`);
        const meta = document.createElement("span");
        meta.className = "meta";
        const parts: string[] = [];
        if (section.start_ms > 0) parts.push(`${clock(section.start_ms)}–${clock(section.end_ms)}`);
        parts.push(hours(section.stats.total_time_s));
        if (!rest) parts.push(distance(section.stats.distance_m));
        meta.textContent = parts.join(" · ");
        item.append(name, meta);
        item.addEventListener("click", () => this.highlight(section.index));
        return item;
      }),
    );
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

  /** Shows the notes or the sections of the selected tour. */
  showTab(tab: TourTab): void {
    this.tab = tab;
    for (const button of document.querySelectorAll<HTMLButtonElement>("#track-detail .tabs [data-tab]")) {
      button.setAttribute("aria-selected", String(button.dataset.tab === tab));
    }
    $("tab-notes").hidden = tab !== "notes";
    $("tab-sections").hidden = tab !== "sections";
  }
}
