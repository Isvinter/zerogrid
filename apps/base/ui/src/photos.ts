/**
 * The photos of the selected tour: pins on the map, the filmstrip over or
 * below the map, the grid of the tab "Fotos", the large view floating on the
 * right and the hover window of a pin.
 */
import { open } from "@tauri-apps/plugin-dialog";
import { api, mediaUrl, type MediaDetail, type TrackDetail } from "./api";
import { dateTime } from "./format";
import { t } from "./i18n";
import { PHOTO_ICONS } from "./icons";
import type { MapView, PhotoPin } from "./map";
import { freeMiddleOffset, PhotoSize } from "./photo-size";
import { isFlight } from "./tour-filter";
import { clock, day, PHOTO_EXTENSIONS, type ToursPanel } from "./tours";

export type { PhotoPin } from "./map";

/** What the photos need from the page around them. */
export interface PhotosHost {
  showMessage(text: string): void;
  showError(e: unknown): void;
  /** "Senden an …" for a photo of the open tour. */
  send(photo: string): void;
}

/** How long the hover window stays after the pointer left the pin. */
const HOVER_CLOSE_MS = 300;

const $ = <T extends HTMLElement>(id: string): T => document.getElementById(id) as T;

/** The photos of a tour by time; photos without a time come last, in import order. */
function orderedPhotos(detail: TrackDetail): MediaDetail[] {
  return detail.media
    .map((media, order) => ({ media, order }))
    .filter(({ media }) => media.record.kind === "photo")
    .sort((a, b) => {
      const ta = a.media.record.time_ms;
      const tb = b.media.record.time_ms;
      if (ta === null || tb === null) return ta === tb ? a.order - b.order : ta === null ? 1 : -1;
      return ta - tb || a.order - b.order;
    })
    .map(({ media }) => media);
}

/** "Foto N · HH:MM" for every photo of the tour, N counting the photos by time. */
export function photoLabels(detail: TrackDetail): Map<string, string> {
  return new Map(
    orderedPhotos(detail).map((media, i) => {
      const time = media.record.time_ms;
      const label =
        time === null ? t("photos.label_untimed", { n: i + 1 }) : t("photos.label", { n: i + 1, time: clock(time) });
      return [media.record.id, label];
    }),
  );
}

/**
 * The pins of a tour's photos: the photos of a rest share one pin in the middle
 * of the rest's points, every other photo with a place has a pin of its own.
 * A photo without a place has no pin.
 */
export function photoPins(detail: TrackDetail): PhotoPin[] {
  const pins: PhotoPin[] = [];
  const rests = new Map<number, PhotoPin>();
  for (const media of orderedPhotos(detail)) {
    const { id, lat, lon } = media.record;
    if (lat === null || lon === null) continue;
    const section = detail.sections.find((s) => s.index === media.section);
    const points = section ? (detail.line[section.index] ?? []) : [];
    if (section?.reason !== "rest" || points.length === 0) {
      pins.push({ ids: [id], lat, lon });
      continue;
    }
    const rest = rests.get(section.index);
    if (rest) {
      rest.ids.push(id);
      continue;
    }
    const pin: PhotoPin = {
      ids: [id],
      lon: points.reduce((sum, [x]) => sum + x, 0) / points.length,
      lat: points.reduce((sum, [, y]) => sum + y, 0) / points.length,
    };
    rests.set(section.index, pin);
    pins.push(pin);
  }
  return pins;
}

/** Whether the file of a photo is on this computer, so that it can be shown. */
const fileHere = (media: MediaDetail) => media.file_state === "here";

/** What stands in place of a photo whose file is not here: "Foto wird geholt …" and so on. */
function placeholder(media: MediaDetail, tag: "span" | "div"): HTMLElement {
  const state = media.file_state === "here" ? "missing" : media.file_state;
  const element = document.createElement(tag);
  element.className = "photo-pending";
  element.dataset.fileState = state;
  element.textContent = t(`photos.file.${state}`);
  return element;
}

/** The tiles of the strip and the grid, by the photo they show; the open one is marked in both. */
const TILES = "#filmstrip button[data-id], #tab-photos button[data-id]";

/**
 * Puts new tiles in place of the old ones; what the user is on stays: the
 * place in the strip and the tile that has the focus (by its photo, or the
 * last tile, which has none).
 */
function replaceKeeping(target: HTMLElement, tiles: HTMLButtonElement[]): void {
  const scroll = target.scrollLeft;
  const focus = document.activeElement;
  const focused = focus instanceof HTMLElement && target.contains(focus) ? (focus.dataset.id ?? "") : null;
  target.replaceChildren(...tiles);
  target.scrollLeft = scroll;
  if (focused === null) return;
  tiles.find((tile) => (tile.dataset.id ?? "") === focused)?.focus({ preventScroll: true });
}

/** Whether a key press belongs to a text field rather than to the photo view. */
export function typing(target: EventTarget | null): boolean {
  return target instanceof HTMLElement && target.closest("input, textarea, select, [contenteditable]") !== null;
}

export class PhotoStrip {
  private detail: TrackDetail | null = null;
  private photos: MediaDetail[] = [];
  private labels = new Map<string, string>();
  /** Labels of the photos of every tour on the map, each numbered within its tour. */
  private pinLabels = new Map<string, string>();
  /** The tour each photo on the map belongs to. */
  private owner = new Map<string, string>();
  /** The photos on the map, by id. */
  private pinMedia = new Map<string, MediaDetail>();
  /** Order of the photos on the map: by tour, then by time. */
  private rank = new Map<string, number>();
  /** The photo shown large, if the view is open. */
  private current: string | null = null;
  private active = false;
  private hoverTimer: number | undefined;
  private overHover = false;
  private readonly size: PhotoSize;
  /** The photos a search found, or `null` for all: only the grid keeps to it. */
  private only: ReadonlySet<string> | null = null;
  private large: (id: string | null) => void = () => undefined;

  constructor(
    private readonly view: MapView,
    private readonly tours: ToursPanel,
    private readonly host: PhotosHost,
  ) {
    $("filmstrip").setAttribute("aria-label", t("photos.strip"));
    for (const name of ["close", "prev", "next", "delete"] as const) {
      const button = $(`photo-${name}`);
      button.innerHTML = PHOTO_ICONS[name];
      button.title = t(`photos.${name}`);
      button.setAttribute("aria-label", t(`photos.${name}`));
    }
    this.size = new PhotoSize($("photo-viewer"), $("map-wrap"));
    for (const grip of document.querySelectorAll<HTMLElement>("#photo-viewer .photo-resize")) {
      grip.addEventListener("mousedown", () => this.hideHover());
      if (grip.dataset.edge === "corner") grip.title = t("photos.resize");
    }
    $("photo-close").addEventListener("click", () => this.close());
    $("photo-prev").addEventListener("click", () => this.step(-1));
    $("photo-next").addEventListener("click", () => this.step(1));
    $("photo-send").addEventListener("click", () => {
      if (this.current !== null) this.host.send(this.current);
    });
    $("photo-delete").addEventListener("click", this.action(() => this.deleteCurrent()));
    document.addEventListener("keydown", (e) => {
      // Taken already, e.g. the arrows by the sidebar's grip or `Escape` by an open menu.
      if (e.defaultPrevented || this.current === null || $("photo-viewer").hidden || typing(e.target)) return;
      if (e.key === "ArrowLeft") this.step(-1);
      else if (e.key === "ArrowRight") this.step(1);
      else if (e.key !== "Escape") return;
      // Held down, it closed what was on top.
      else if (!e.repeat) this.close();
      e.preventDefault();
    });

    const hover = $("photo-hover");
    hover.addEventListener("mouseenter", () => {
      this.overHover = true;
      window.clearTimeout(this.hoverTimer);
    });
    hover.addEventListener("mouseleave", () => {
      this.overHover = false;
      this.hideHoverSoon();
    });

    tours.onSelect((detail) => this.update(detail));
    tours.countPhotosWith(() => this.count());
    tours.onShown((details) => this.showPins(details));
    view.onPhotoPins({
      open: (id) => this.openAny(id),
      hover: (ids, at) => this.showHover(ids, at),
      leave: () => this.hideHoverSoon(),
    });
  }

  /** Shows the photos only in the "Touren" section. */
  setActive(active: boolean): void {
    this.active = active;
    if (!active) {
      this.close();
      this.hideHover();
    }
    this.renderStrip();
  }

  /** Puts the filmstrip into `target`, or with `null` over the map. */
  dock(target: HTMLElement | null): void {
    const strip = $("filmstrip");
    if (strip.parentElement === (target ?? $("map-wrap"))) return;
    // Both are lost with the move.
    const scroll = strip.scrollLeft;
    const focus = document.activeElement;
    if (target) target.append(strip);
    else $("photo-hover").after(strip);
    strip.scrollLeft = scroll;
    if (focus instanceof HTMLElement && strip.contains(focus)) focus.focus({ preventScroll: true });
  }

  /** Scrolls the filmstrip to the photo shown large, which may have been opened while the strip was hidden. */
  showSelected(): void {
    document.querySelector("#filmstrip button.selected")?.scrollIntoView({ block: "nearest", inline: "nearest" });
  }

  /** The label of a photo of the selected tour and its day, if the tour has it. */
  describe(id: string): { title: string; facts: string } | null {
    const media = this.photos.find((photo) => photo.record.id === id);
    if (!media || !this.detail) return null;
    const time = media.record.time_ms;
    const tour = this.tours.titleOf(this.detail.record.id) ?? "";
    return { title: this.labels.get(id) ?? "", facts: [time === null ? "" : day(time), tour].filter((part) => part).join(" · ") };
  }

  /** How many photos of the selected tour the filmstrip and the grid show. */
  count(): number {
    return this.photos.length;
  }

  /**
   * Leaves only these photos in the grid, or all with `null`, and returns how
   * many. Their tiles stay the same: no picture is loaded again.
   */
  showOnly(only: ReadonlySet<string> | null): number {
    this.only = only;
    let shown = 0;
    for (const tile of $("tab-photos").querySelectorAll<HTMLElement>("button[data-id]")) {
      tile.hidden = !this.inGrid(tile.dataset.id!);
      if (!tile.hidden) shown++;
    }
    return shown;
  }

  private inGrid(id: string): boolean {
    return this.only === null || this.only.has(id);
  }

  /** Calls `handler` with the photo shown large, again when its tour is read anew, and with `null` when it closes. */
  onLarge(handler: (id: string | null) => void): void {
    this.large = handler;
  }

  /** Lets the user choose photos and adds them to the selected tour. */
  add(): void {
    this.action(() => this.addPhotos())();
  }

  /** The selected tour or its photos changed. */
  private update(detail: TrackDetail | null): void {
    const sameTour = detail !== null && detail.record.id === this.detail?.record.id;
    this.detail = detail;
    this.photos = detail ? orderedPhotos(detail) : [];
    this.labels = detail ? photoLabels(detail) : new Map();
    if (!sameTour) this.only = null;
    this.hideHover();
    // Also when its file went: the view shows only photos that are here.
    if (!sameTour || (this.current !== null && !this.openable(this.current))) this.close();
    this.renderStrip();
    this.renderGrid($("tab-photos"));
    if (this.current !== null) this.renderViewer();
  }

  /** Pins for the photos of every tour on the map: the selected one and the ticked ones. */
  private showPins(details: TrackDetail[]): void {
    this.pinLabels = new Map();
    this.owner = new Map();
    this.rank = new Map();
    this.pinMedia = new Map(details.flatMap((detail) => detail.media.map((media) => [media.record.id, media])));
    for (const detail of details) {
      for (const [id, label] of photoLabels(detail)) {
        this.pinLabels.set(id, label);
        this.owner.set(id, detail.record.id);
        this.rank.set(id, this.rank.size);
      }
    }
    this.view.setPhotoPins(details.flatMap(photoPins));
  }

  /** Opens a photo of any tour on the map; one of another tour selects that tour first. */
  private openAny(id: string): void {
    const tour = this.owner.get(id);
    if (tour === undefined || tour === this.detail?.record.id) {
      this.open(id);
      return;
    }
    this.action(async () => {
      await this.openOf(tour, id);
    })();
  }

  /** Opens a photo of any tour, which is selected first; `false`: that did not work. */
  async openOf(tour: string, id: string): Promise<boolean> {
    if (tour !== this.detail?.record.id) await this.tours.select(tour);
    if (tour !== this.detail?.record.id) return false;
    this.open(id);
    return this.current === id;
  }

  /**
   * The one tile of a photo, in the filmstrip and in the grid of the tab
   * "Fotos" alike: its picture, or what stands in its place, its label as the
   * title, and the mark of the photo shown large.
   */
  thumb(media: MediaDetail): HTMLButtonElement {
    const id = media.record.id;
    const button = document.createElement("button");
    button.type = "button";
    button.dataset.id = id;
    button.title = this.labels.get(id) ?? "";
    button.classList.toggle("selected", id === this.current);
    if (!fileHere(media)) {
      // Nothing to open: the photo view does not open for it.
      const pending = placeholder(media, "span");
      button.classList.add("pending");
      button.title = [this.labels.get(id), pending.textContent].filter((part) => part).join(" · ");
      button.append(pending);
      return button;
    }
    const img = document.createElement("img");
    img.loading = "lazy";
    img.alt = this.labels.get(id) ?? "";
    img.src = mediaUrl(id, true);
    button.append(img);
    button.addEventListener("click", () => this.open(id));
    return button;
  }

  /** The photos of the selected tour as a grid in `target`, the last tile "+ Foto hinzufügen". */
  renderGrid(target: HTMLElement): void {
    const add = document.createElement("button");
    add.type = "button";
    add.id = "photo-add-tile";
    add.textContent = t("photos.add_tile");
    add.addEventListener("click", () => this.add());
    const tiles = this.photos.map((media) => {
      const tile = this.thumb(media);
      tile.hidden = !this.inGrid(media.record.id);
      return tile;
    });
    replaceKeeping(target, [...tiles, add]);
  }

  private renderStrip(): void {
    const strip = $("filmstrip");
    strip.hidden = !this.active || this.detail === null;
    if (strip.hidden) return;
    const add = document.createElement("button");
    add.type = "button";
    add.className = "add";
    add.textContent = "＋";
    add.title = t("photos.add");
    add.setAttribute("aria-label", t("photos.add"));
    add.addEventListener("click", () => this.add());
    replaceKeeping(strip, [...this.photos.map((media) => this.thumb(media)), add]);
  }

  /** Whether the photo is one of the selected tour and its file is here. */
  private openable(id: string): boolean {
    const media = this.photos.find((photo) => photo.record.id === id);
    return media !== undefined && fileHere(media);
  }

  /** Opens a photo large and moves the map to its place, keeping the zoom. */
  private open(id: string): void {
    // Not active: "Touren" was left while the photo was being loaded.
    if (!this.active || !this.labels.has(id) || !this.openable(id)) return;
    this.current = id;
    this.hideHover();
    $("photo-viewer").hidden = false;
    this.renderViewer();
    for (const button of document.querySelectorAll<HTMLElement>(TILES)) {
      const selected = button.dataset.id === id;
      button.classList.toggle("selected", selected);
      if (selected && $("filmstrip").contains(button)) button.scrollIntoView({ block: "nearest", inline: "nearest" });
    }
    const { lat, lon } = this.photos.find((media) => media.record.id === id)!.record;
    if (lat !== null && lon !== null) this.view.showPlace({ lat, lon }, this.visibleMiddleOffset());
  }

  private visibleMiddleOffset(): [number, number] {
    const [map, viewer, strip] = ["map", "photo-viewer", "filmstrip"].map((id) => $(id).getBoundingClientRect());
    // Below the map the filmstrip covers nothing of it.
    const below = new DOMRect(map!.left, map!.bottom, map!.width, 0);
    return freeMiddleOffset(map!, viewer!, $("map-wrap").contains($("filmstrip")) ? strip! : below);
  }

  private renderViewer(): void {
    const index = this.photos.findIndex((media) => media.record.id === this.current);
    const media = this.photos[index];
    if (!media || !this.detail) return;
    const record = media.record;
    const label = this.labels.get(record.id) ?? "";
    $("photo-title").textContent = label;
    $("photo-date").textContent = record.time_ms === null ? "" : dateTime(record.time_ms);
    const img = $<HTMLImageElement>("photo-image");
    const src = mediaUrl(record.id);
    if (img.getAttribute("src") !== src) img.src = src;
    img.alt = label;
    const section = this.detail.sections.find((s) => s.index === media.section);
    const place = section ? (section.reason === "rest" ? t("tours.rest") : t(`activity.${section.activity}`)) : null;
    $("photo-details").textContent = [record.original_name, place].filter((part) => part).join(" · ");
    // Flights are not sent, so neither are their photos.
    $("photo-send").hidden = isFlight(this.detail.record);
    const shown = this.photos.filter(fileHere);
    const at = shown.indexOf(media);
    $<HTMLButtonElement>("photo-prev").disabled = at <= 0;
    $<HTMLButtonElement>("photo-next").disabled = at < 0 || at >= shown.length - 1;
    this.large(record.id);
  }

  /** Pages to the previous (-1) or next (1) photo whose file is here. */
  private step(by: number): void {
    const shown = this.photos.filter(fileHere);
    const index = shown.findIndex((media) => media.record.id === this.current);
    const next = shown[index + by];
    if (index >= 0 && next) this.open(next.record.id);
  }

  private close(): void {
    this.size.stop();
    this.current = null;
    this.large(null);
    $("photo-viewer").hidden = true;
    for (const button of document.querySelectorAll<HTMLElement>(TILES)) button.classList.remove("selected");
  }

  /** Deletes the photo shown after asking; shows the next one, or the one before the last. */
  private async deleteCurrent(): Promise<void> {
    const id = this.current;
    if (id === null || !(await this.tours.confirm(t("photos.delete_confirm")))) return;
    const shown = this.photos.filter(fileHere);
    const index = shown.findIndex((media) => media.record.id === id);
    const then = shown[index + 1] ?? shown[index - 1] ?? null;
    await api.mediaDelete(id);
    await this.tours.reload();
    if (then && this.labels.has(then.record.id)) this.open(then.record.id);
    else this.close();
  }

  private async addPhotos(): Promise<void> {
    const picked = await open({ multiple: true, filters: [{ name: t("dialog.images"), extensions: PHOTO_EXTENSIONS }] });
    if (picked) await this.tours.importPaths(picked);
  }

  /** Shows the photos of a pin as small pictures next to it. */
  private showHover(ids: string[], at: { x: number; y: number }): void {
    window.clearTimeout(this.hoverTimer);
    const known = ids.filter((id) => this.pinLabels.has(id));
    known.sort((a, b) => (this.rank.get(a) ?? 0) - (this.rank.get(b) ?? 0));
    const hover = $("photo-hover");
    if (!this.active || known.length === 0) {
      this.hideHover();
      return;
    }
    hover.replaceChildren(
      ...known.map((id) => {
        const figure = document.createElement("figure");
        const caption = document.createElement("figcaption");
        caption.textContent = this.pinLabels.get(id) ?? "";
        const media = this.pinMedia.get(id);
        if (media && !fileHere(media)) {
          figure.classList.add("pending");
          figure.append(placeholder(media, "div"), caption);
          return figure;
        }
        const img = document.createElement("img");
        img.loading = "lazy";
        img.alt = this.pinLabels.get(id) ?? "";
        img.src = mediaUrl(id, true);
        figure.append(img, caption);
        figure.addEventListener("click", () => this.openAny(id));
        return figure;
      }),
    );
    hover.hidden = false;
    // Next to the pin, inside the map; the window's size is capped in style.css and it scrolls.
    const map = $("map");
    const gap = 16;
    const margin = 12;
    hover.scrollTop = 0;
    const width = hover.offsetWidth;
    const height = hover.offsetHeight;
    const left =
      at.x + gap + width <= map.clientWidth - margin ? at.x + gap : Math.max(at.x - gap - width, margin);
    const top = Math.min(Math.max(at.y - height / 2, margin), Math.max(map.clientHeight - height - margin, margin));
    hover.style.left = `${left}px`;
    hover.style.top = `${top}px`;
  }

  private hideHoverSoon(): void {
    window.clearTimeout(this.hoverTimer);
    this.hoverTimer = window.setTimeout(() => {
      if (!this.overHover) this.hideHover();
    }, HOVER_CLOSE_MS);
  }

  private hideHover(): void {
    window.clearTimeout(this.hoverTimer);
    this.overHover = false;
    $("photo-hover").hidden = true;
  }

  /** Runs a user action and reports failures in the message line. */
  private action(run: () => Promise<void>): () => void {
    return () => {
      this.host.showMessage("");
      run().catch((e) => this.host.showError(e));
    };
  }
}
