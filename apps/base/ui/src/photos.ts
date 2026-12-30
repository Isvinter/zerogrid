/**
 * The photos of the selected tour: pins on the map, the filmstrip over or
 * below the map, the grid of the tab "Fotos", the large view floating on the
 * right and the hover window of a pin. Those of photo folders that were taken
 * on it stand among them, but are only shown: they are somebody's originals.
 */
import { open } from "@tauri-apps/plugin-dialog";
import { api, library, type FolderPhoto, type LibraryHit, type TrackDetail } from "./api";
import { dateTime } from "./format";
import { t } from "./i18n";
import { PHOTO_ICONS } from "./icons";
import { LargePicture } from "./large-picture";
import type { MapView, PhotoPin } from "./map";
import { PhotoHover, type PinnedPhoto } from "./photo-hover";
import { freeMiddleOffset, PhotoSize } from "./photo-size";
import { awayText, fileHere, photoUrl, PhotoTiles } from "./photo-tiles";
import { isFlight } from "./tour-filter";
import { FolderPhotos, labelsOf, pinsOf, speakWith, tourPhotos, type TourPhoto } from "./tour-photos";
import { clock, day, PHOTO_EXTENSIONS, type ToursPanel } from "./tours";

export type { PhotoPin } from "./map";

speakWith(t, clock);

/** What the photos need from the page around them. */
export interface PhotosHost {
  showMessage(text: string): void;
  showError(e: unknown): void;
  /** "Senden an …" for a photo of the open tour. */
  send(photo: string): void;
}

const $ = <T extends HTMLElement>(id: string): T => document.getElementById(id) as T;

/** Whether a key press belongs to a text field rather than to the photo view. */
export function typing(target: EventTarget | null): boolean {
  return target instanceof HTMLElement && target.closest("input, textarea, select, [contenteditable]") !== null;
}

export class PhotoStrip {
  private detail: TrackDetail | null = null;
  /** Its own photos and those of `folder`, by time. */
  private photos: TourPhoto[] = [];
  /** Those of photo folders that were taken on it. */
  private readonly folder = new FolderPhotos(
    library.onTour,
    () => this.folderChanged(),
    (code) => void api.log("error", `folder photos of a tour: ${code}`),
  );
  private readonly folderHandlers: (() => void)[] = [];
  private labels = new Map<string, string>();
  /** The tours on the map. */
  private shown: TrackDetail[] = [];
  /** The tour each photo on the map belongs to. */
  private owner = new Map<string, string>();
  /** The photo shown large, if the view is open. */
  private current: string | null = null;
  private active = false;
  private readonly hover = new PhotoHover((id) => this.openAny(id));
  private readonly size: PhotoSize;
  /** The photos a search found, or `null` for all: only the grid keeps to it. */
  private only: ReadonlySet<string> | null = null;
  private large: (photo: LibraryHit | null) => void = () => undefined;
  private pictured: (image: HTMLImageElement) => void = () => undefined;
  private readonly picture: LargePicture<HTMLImageElement>;
  /** The address of the photo `picture` shows. */
  private pictureOf: string | null = null;
  private readonly strip: PhotoTiles;
  private readonly grid: PhotoTiles;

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
    const open = (id: string) => this.open(id);
    const plus = this.addTile("＋");
    plus.className = "add";
    plus.title = t("photos.add");
    plus.setAttribute("aria-label", t("photos.add"));
    this.strip = new PhotoTiles($("filmstrip"), $("filmstrip"), plus, open);
    const more = this.addTile(t("photos.add_tile"));
    more.id = "photo-add-tile";
    this.grid = new PhotoTiles($("tab-photos"), $("sidebar"), more, open);
    this.picture = new LargePicture({
      make: () => document.createElement("img"),
      put: (picture) => this.putPicture(picture),
      // The full one may still come: until then nothing is said.
      smallFailed: () => ($("photo-image").style.visibility = "hidden"),
      told: (state) => this.showAway(state === "failed"),
    });
    // It takes the focus only when the button that had it goes.
    $("photo-viewer").tabIndex = -1;
    this.size = new PhotoSize($("photo-viewer"), $("map-wrap"));
    for (const grip of document.querySelectorAll<HTMLElement>("#photo-viewer .photo-resize")) {
      grip.addEventListener("mousedown", () => this.hover.hide());
      if (grip.dataset.edge === "corner") grip.title = t("photos.resize");
    }
    $("photo-close").addEventListener("click", () => this.close());
    $("photo-prev").addEventListener("click", () => this.step(-1));
    $("photo-next").addEventListener("click", () => this.step(1));
    $("photo-send").addEventListener("click", () => {
      const photo = this.ownCurrent();
      if (photo !== null) this.host.send(photo.id);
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

    tours.onSelect((detail) => this.update(detail));
    tours.countPhotosWith(() => this.count());
    tours.onShown((details) => this.showPins(details));
    view.onPhotoPins({
      open: (id) => this.openAny(id),
      hover: (ids, at) => (this.active ? this.hover.show(ids, at) : this.hover.hide()),
      leave: () => this.hover.hideSoon(),
    });
  }

  /** Shows the photos only in the "Touren" section. */
  setActive(active: boolean): void {
    this.active = active;
    if (!active) {
      this.close();
      this.hover.hide();
    }
    this.renderStrip();
    // Folders may have been added, removed or connected meanwhile.
    if (active) this.lookAtFolders();
  }

  /** The photo folders may have others by now, or be connected again. */
  lookAtFolders(): void {
    this.folder.again();
    this.strip.tryAgain();
    this.grid.tryAgain();
    this.picture.again();
  }

  /** Another account is open, or none: nothing of the folders of the last one stays. */
  reset(): void {
    this.folder.reset();
  }

  /** The photos of folders among those of the selected tour. */
  folderPhotos(): readonly FolderPhoto[] {
    return this.folder.now;
  }

  /** Calls `handler` when photos of folders came to the selected tour or went, without anything else of it. */
  onFolderPhotos(handler: () => void): void {
    this.folderHandlers.push(handler);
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

  /** The label of a photo the selected tour has itself, and its day. */
  describe(id: string): { title: string; facts: string } | null {
    const photo = this.own(id);
    if (photo === null || !this.detail) return null;
    const tour = this.tours.titleOf(this.detail.record.id) ?? "";
    const taken = photo.time_ms === null ? "" : day(photo.time_ms);
    return { title: this.labels.get(id) ?? "", facts: [taken, tour].filter((part) => part).join(" · ") };
  }

  /** A photo the selected tour has itself: only such a one is sent, deleted or opened by its id. */
  private own(id: string | null): TourPhoto | null {
    return this.photos.find((photo) => photo.id === id && !photo.folder) ?? null;
  }

  /** The photo shown large, if the tour has it itself. */
  private ownCurrent(): TourPhoto | null {
    return this.own(this.current);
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
    return this.grid.filter((id) => this.inGrid(id));
  }

  private inGrid(id: string): boolean {
    return this.only === null || this.only.has(id);
  }

  /** Calls `handler` with the photo shown large, again when its tour is read anew, and with `null` when it closes. */
  onLarge(handler: (photo: LibraryHit | null) => void): void {
    this.large = handler;
  }

  /** Calls `handler` with each picture that takes the place of the one in large: the small one, then the full one. */
  onPicture(handler: (image: HTMLImageElement) => void): void {
    this.pictured = handler;
  }

  /** Lets the user choose photos and adds them to the selected tour. */
  add(): void {
    this.action(() => this.addPhotos())();
  }

  /** The selected tour or its photos changed. */
  private update(detail: TrackDetail | null): void {
    const sameTour = detail !== null && detail.record.id === this.detail?.record.id;
    this.detail = detail;
    if (!sameTour) this.only = null;
    this.hover.hide();
    // Also if it is the same one: what it has itself now is not shown twice.
    this.folder.of(detail?.record.id ?? null);
    this.show(sameTour);
  }

  /** The photos of folders came, or others did. */
  private folderChanged(): void {
    this.show(true);
    this.showPins(this.shown);
    this.tours.showPhotoCount();
    for (const handler of this.folderHandlers) handler();
  }

  /** Shows the photos of the tour as they are now. */
  private show(sameTour: boolean): void {
    this.photos = this.detail ? tourPhotos(this.detail, this.folder.now) : [];
    this.labels = labelsOf(this.photos);
    // Also when its file went: the view shows only photos that are here.
    if (!sameTour || (this.current !== null && !this.openable(this.current))) this.close();
    this.renderStrip();
    this.renderGrid();
    if (this.current !== null) this.renderViewer();
  }

  /** Pins for the photos of every tour on the map: the selected one and the ticked ones, those without the photos of folders. */
  private showPins(details: TrackDetail[]): void {
    this.owner = new Map();
    // By tour, then by time; each numbered within its tour.
    const pinned = new Map<string, PinnedPhoto>();
    this.shown = details;
    const pins: PhotoPin[] = [];
    for (const detail of details) {
      const photos = tourPhotos(detail, detail.record.id === this.detail?.record.id ? this.folder.now : []);
      const labels = labelsOf(photos);
      for (const photo of photos) {
        pinned.set(photo.id, { photo, label: labels.get(photo.id) ?? "" });
        this.owner.set(photo.id, detail.record.id);
      }
      pins.push(...pinsOf(detail, photos));
    }
    this.hover.know(pinned);
    this.view.setPhotoPins(pins);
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

  /** Opens a photo a tour has itself; the tour is selected first. `false`: that did not work. */
  async openOf(tour: string, id: string): Promise<boolean> {
    if (tour !== this.detail?.record.id) await this.tours.select(tour);
    if (tour !== this.detail?.record.id || this.own(id) === null) return false;
    this.open(id);
    return this.current === id;
  }

  /** The tile behind the photos that lets the user choose more. */
  private addTile(text: string): HTMLButtonElement {
    const add = document.createElement("button");
    add.type = "button";
    add.textContent = text;
    add.addEventListener("click", () => this.add());
    return add;
  }

  /** The photos of the selected tour in the tab "Fotos", the last tile "+ Foto hinzufügen". */
  private renderGrid(): void {
    const { photos, labels, current } = this;
    this.grid.show({ photos, labels, current, fits: (id) => this.inGrid(id) });
  }

  private renderStrip(): void {
    const strip = $("filmstrip");
    strip.hidden = !this.active || this.detail === null;
    if (strip.hidden) return;
    const { photos, labels, current } = this;
    this.strip.show({ photos, labels, current, fits: () => true });
  }

  /** Whether the photo is one of the selected tour and its file is here. */
  private openable(id: string): boolean {
    const photo = this.photos.find((one) => one.id === id);
    return photo !== undefined && fileHere(photo);
  }

  /** Opens a photo large and moves the map to its place, keeping the zoom. */
  private open(id: string): void {
    // Not active: "Touren" was left while the photo was being loaded.
    if (!this.active || !this.labels.has(id) || !this.openable(id)) return;
    this.current = id;
    this.hover.hide();
    $("photo-viewer").hidden = false;
    this.renderViewer();
    this.strip.select(id);
    this.grid.select(id);
    this.showSelected();
    const { lat, lon } = this.photos.find((photo) => photo.id === id)!;
    if (lat !== null && lon !== null) this.view.showPlace({ lat, lon }, this.visibleMiddleOffset());
  }

  private visibleMiddleOffset(): [number, number] {
    const [map, viewer, strip] = ["map", "photo-viewer", "filmstrip"].map((id) => $(id).getBoundingClientRect());
    // Below the map the filmstrip covers nothing of it.
    const below = new DOMRect(map!.left, map!.bottom, map!.width, 0);
    return freeMiddleOffset(map!, viewer!, $("map-wrap").contains($("filmstrip")) ? strip! : below);
  }

  private renderViewer(): void {
    const photo = this.photos.find(({ id }) => id === this.current);
    if (!photo || !this.detail) return;
    const { id, folder, time_ms } = photo;
    const label = this.labels.get(id) ?? "";
    $("photo-title").textContent = label;
    $("photo-date").textContent = time_ms === null ? "" : dateTime(time_ms);
    const full = photoUrl(photo);
    if (this.pictureOf !== full) {
      this.pictureOf = full;
      this.picture.show({ small: photoUrl(photo, true), full });
    }
    $<HTMLImageElement>("photo-image").alt = label;
    $("photo-gone").textContent = awayText(photo);
    const section = this.detail.sections.find((s) => s.index === photo.section);
    const place = section ? (section.reason === "rest" ? t("tours.rest") : t(`activity.${section.activity}`)) : null;
    const from = folder ? t("photos.folder") : photo.name;
    $("photo-details").textContent = [from, place].filter((part) => part).join(" · ");
    const [send, remove] = [$("photo-send"), $("photo-delete")];
    const focused = document.activeElement;
    // Flights are not sent, so neither are their photos.
    send.hidden = folder || isFlight(this.detail.record);
    remove.hidden = folder;
    // The keys go on, and what is pressed does nothing.
    if ((focused === send || focused === remove) && (focused as HTMLElement).hidden) $("photo-viewer").focus({ preventScroll: true });
    const shown = this.photos.filter(fileHere);
    const at = shown.indexOf(photo);
    $<HTMLButtonElement>("photo-prev").disabled = at <= 0;
    $<HTMLButtonElement>("photo-next").disabled = at < 0 || at >= shown.length - 1;
    this.large({ id, tour: !folder });
  }

  /** Puts a picture of the photo shown large in the place of the last one. */
  private putPicture(picture: HTMLImageElement): void {
    picture.id = "photo-image";
    picture.alt = this.labels.get(this.current ?? "") ?? "";
    $("photo-image").replaceWith(picture);
    this.showAway(false);
    this.pictured(picture);
  }

  /** The photo shown large cannot be loaded: that is said in its place. */
  private showAway(away: boolean): void {
    $("photo-image").hidden = away;
    $("photo-gone").hidden = !away;
  }

  /** Pages to the previous (-1) or next (1) photo whose file is here. */
  private step(by: number): void {
    const shown = this.photos.filter(fileHere);
    const index = shown.findIndex(({ id }) => id === this.current);
    const next = shown[index + by];
    if (index >= 0 && next) this.open(next.id);
  }

  private close(): void {
    this.size.stop();
    this.current = this.pictureOf = null;
    this.picture.drop();
    this.large(null);
    $("photo-viewer").hidden = true;
    this.strip.select(null);
    this.grid.select(null);
  }

  /** Deletes the photo shown after asking; shows the next one, or the one before the last. */
  private async deleteCurrent(): Promise<void> {
    const asked = this.ownCurrent()?.id;
    if (asked === undefined || !(await this.tours.confirm(t("photos.delete_confirm")))) return;
    // Another photo is shown by now: the question was not about that one.
    if (this.ownCurrent()?.id !== asked) return;
    const shown = this.photos.filter(fileHere);
    const index = shown.findIndex(({ id }) => id === asked);
    const then = shown[index + 1] ?? shown[index - 1] ?? null;
    await api.mediaDelete(asked);
    await this.tours.reload();
    if (then && this.labels.has(then.id)) this.open(then.id);
    else this.close();
  }

  private async addPhotos(): Promise<void> {
    const picked = await open({ multiple: true, filters: [{ name: t("dialog.images"), extensions: PHOTO_EXTENSIONS }] });
    if (picked) await this.tours.importPaths(picked);
  }

  /** Runs a user action and reports failures in the message line. */
  private action(run: () => Promise<void>): () => void {
    return () => {
      this.host.showMessage("");
      run().catch((e) => this.host.showError(e));
    };
  }
}
