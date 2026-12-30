/**
 * What the photos of a tour show: the search above them in the tab
 * "Fotos", the label in the large view, and "Fotos einordnen" for all
 * photos in "Einstellungen → Kreativ". Only what is in sight asks the core.
 */
import { library, people, photoSearch, type FacesState, type FoundPhoto, type LabelState, type LibraryHit, type PhotoLabel, type TrackDetail } from "./api";
import { make } from "./gear-form";
import { t } from "./i18n";
import { keyOf } from "./library-logic";
import { PhotoHits } from "./photo-hits";
import type { LabelRun } from "./photo-run";
import { LabelLine, PhotoFinder } from "./photo-search";
import { looksFor, NamedPersons, openLine, readKnown, ShownLabel, type Known, type Query } from "./photo-search-logic";
import type { PhotoStrip } from "./photos";
import { beginOf, isFlight, isUsable } from "./tour-filter";
import { folderHits, folderQuery } from "./tour-photos";
import { day, type ToursPanel } from "./tours";

export interface PhotoLabelsHost {
  openSettings(): void;
  /** This photo is in large now, or none. */
  large(photo: LibraryHit | null): void;
  showMessage(text: string): void;
  showError(e: unknown): void;
}

const $ = <T extends HTMLElement>(id: string): T => document.getElementById(id) as T;

/** Photos of these tours, or of all, that have no label but could get one. */
const unlabelled = ({ labelled, all }: LabelState): number => all - labelled;

/** The photos of the open tour, and with "alle Touren" those of all. */
export class TourPhotoLabels {
  private readonly finder: PhotoFinder;
  private readonly label: ShownLabel;
  private inLarge: LibraryHit | null = null;
  /** The open tour, if it shows photos. */
  private tour: string | null = null;
  /** The photos it has itself, and whether their files are on this computer. */
  private known = new Map<string, boolean>();
  private state: Known | null = null;
  /** Other tours have labels; `null`: not asked since this one was opened. */
  private others: { elsewhere: boolean | null } = { elsewhere: null };
  private readonly persons = new NamedPersons(() => people.count());
  private readonly hits: PhotoHits;
  /** The tour of the hit being opened: the search stays for it. */
  private opening: string | null = null;
  /** How many photos fit; `null`: nothing is looked for, or there is no answer yet. */
  private found: number | null = null;
  /** What `found` was asked with. */
  private query: Query = { text: "", shows: null };
  private active = false;
  /** Only the newest answer counts. */
  private looks = 0;
  private finds = 0;

  constructor(
    private readonly tours: ToursPanel,
    private readonly photos: PhotoStrip,
    private readonly run: LabelRun,
    private readonly host: PhotoLabelsHost,
  ) {
    this.finder = new PhotoFinder("tour-labels", () => $(this.finder?.search.everywhere() ? "photo-hits" : "tab-photos"), run, {
      allId: "photo-search-all",
      changed: () => {
        // Else what is known is of the photos shown until now.
        const same = this.state?.everywhere === this.finder.search.everywhere();
        void (same ? this.find() : this.look());
      },
      tours: () => (this.state?.everywhere ? null : this.tour === null ? [] : [this.tour]),
      openSettings: () => host.openSettings(),
      showError: (e) => host.showError(e),
    });
    this.finder.el.id = "photo-finder";
    $("photo-finder").replaceWith(this.finder.el);
    this.hits = new PhotoHits($("photo-hits"), {
      describe: (hit) => this.describe(hit),
      open: (hit) => void this.open(hit),
    });
    this.label = new ShownLabel({ ask: () => labelOf(this.inLarge!), wait: hideLabel, show: showLabel });
    photos.onLarge((photo) => {
      this.inLarge = photo;
      this.label.of(photo && keyOf(photo));
      host.large(photo);
    });
    photos.onFolderPhotos(() => this.selected(tours.selected()));
    run.follow({
      draw: () => this.render(),
      look: () => {
        this.label.again();
        void this.look();
      },
    });
    tours.onSelect((detail) => this.selected(detail));
    tours.onRename(() => {
      // The hits of all tours name them.
      if (this.active && this.state?.everywhere) void this.find();
    });
  }

  /** "Touren" came into sight, or went. */
  setActive(active: boolean): void {
    if (active === this.active) return;
    // What went on out of sight is not said.
    if (active) this.finder.show(null);
    this.active = active;
    void this.look();
  }

  /** `faces:run`. */
  facesTold({ running, model }: FacesState): void {
    if (running === null && model !== "loading") this.personsChanged();
  }

  /** Somebody may have a name by now, or nobody any more. A search that is there stays: it must not go under the user's hands. */
  personsChanged(): void {
    this.persons.forget();
    if (!this.state?.searchable) void this.look();
  }

  /** Another account is open, or none, or all persons were deleted: what is looked for may be a name. */
  peopleReset(): void {
    this.persons.forget();
    this.clear();
    void this.look();
  }

  /** Another tour is open, this one was read anew, or it shows other photos of folders. */
  private selected(detail: TrackDetail | null): void {
    const tour = detail !== null && !isFlight(detail.record) && this.photos.count() > 0 ? detail.record.id : null;
    const photos = new Map<string, boolean>();
    if (tour !== null) {
      for (const { record, file_state } of detail!.media) {
        if (record.kind === "photo") photos.set(record.id, file_state === "here");
      }
    }
    const before = this.known;
    this.known = photos;
    if (tour !== this.tour) {
      this.tour = tour;
      this.state = null;
      this.others = { elsewhere: null };
      if (this.opening === null || (tour !== null && tour !== this.opening)) this.clear();
      this.render();
    } else if (tour !== null) {
      // The run does not know those that came, nor those whose file came.
      if ([...photos].some(([id, here]) => here && !before.get(id))) this.run.photosChanged([tour]);
      if (!this.finder.search.everywhere() && [...photos.keys()].some((id) => !before.has(id))) {
        // Else what was just added is nowhere to be seen.
        this.clear();
        this.render();
      }
    }
    void this.look();
  }

  /** Nothing is looked for any more: all photos are there. */
  private clear(): void {
    this.finds++;
    this.finder.search.reset();
    this.found = null;
    this.photos.showOnly(null);
  }

  private async look(): Promise<void> {
    const { tour } = this;
    const look = ++this.looks;
    if (!this.active || tour === null) return;
    try {
      const known = await readKnown({
        everywhere: () => this.finder.search.everywhere(),
        read: (all) => this.run.look(all ? null : [tour]),
        newest: () => look === this.looks,
        named: () => this.named(),
        others: this.others,
      });
      if (known === null) return;
      // Else it counts the photos of the other place until the answer.
      if (known.everywhere !== this.state?.everywhere) this.found = null;
      this.state = known;
      // Before the line, so that both are of the same labels.
      if (known.searchable) await this.find();
      else this.clear();
      if (look === this.looks) this.render();
    } catch (e) {
      if (look === this.looks) this.host.showError(e);
    }
  }

  /** Whether there is something to find without a label in any tour: somebody has a name, or photos of folders have labels. */
  private async named(): Promise<boolean> {
    if (await this.persons.any()) return true;
    if (this.photos.folderPhotos().length === 0) return false;
    return photoSearch.library().then(({ labelled }) => labelled > 0, () => false);
  }

  /** Which photos of the open tour fit, those of folders among them. */
  private async findHere(tour: string, query: Query): Promise<Set<string>> {
    const folder = this.photos.folderPhotos();
    const [{ found }, ofFolders] = await Promise.all([
      photoSearch.find(query, { tours: [tour] }),
      folder.length === 0 ? [] : library.find(folderQuery(query, folder)).then((all) => folderHits(all, folder)),
    ]);
    return new Set([...found.map(({ media }) => media), ...ofFolders]);
  }

  private async find(): Promise<void> {
    const { tour, state } = this;
    const query = this.finder.search.query();
    const find = ++this.finds;
    if (tour === null || state === null) return;
    const { everywhere } = state;
    const fresh = JSON.stringify(query) !== JSON.stringify(this.query);
    if (!looksFor(query)) {
      this.found = null;
      this.query = query;
      if (everywhere) this.hits.show([], true);
      else this.photos.showOnly(null);
      this.render();
      return;
    }
    try {
      // "alle Touren" are the photos tours have themselves.
      const all = everywhere ? (await photoSearch.find(query, "all")).found : null;
      const here = everywhere ? null : await this.findHere(tour, query);
      if (find !== this.finds) return;
      this.query = query;
      if (all !== null) {
        this.hits.show(all, fresh);
        this.found = all.length;
      } else {
        this.found = this.photos.showOnly(here);
      }
      this.render();
    } catch (e) {
      if (find === this.finds) this.host.showError(e);
    }
  }

  private describe({ tour, tour_name, time_ms }: FoundPhoto): { name: string; day: string } {
    const item = this.tours.item(tour);
    const time = isUsable(time_ms) ? time_ms : item && beginOf(item);
    return { name: tour_name ?? this.tours.titleOf(tour) ?? "", day: time === null ? "" : day(time) };
  }

  /** Opens a photo found elsewhere: what was looked for here has nothing to do with it. */
  openFresh(photo: Pick<FoundPhoto, "media" | "tour">): void {
    if (this.opening === null) this.clear();
    void this.open(photo);
  }

  /** Opens a hit as a pin on the map does. The words stay, so that "alle Touren" leads back to the hits. */
  private async open({ media, tour }: Pick<FoundPhoto, "media" | "tour">): Promise<void> {
    if (this.opening !== null) return;
    if (!this.tours.knows(tour)) {
      this.host.showMessage(t("labels.gone.tour"));
      void this.look();
      return;
    }
    this.host.showMessage("");
    this.opening = tour;
    this.finder.search.stayHere();
    try {
      const opened = await this.photos.openOf(tour, media);
      if (!opened && !this.tours.knows(tour)) this.host.showMessage(t("labels.gone.tour"));
      else if (!opened && this.tour === tour) this.host.showMessage(t("labels.gone.photo"));
    } catch (e) {
      this.host.showError(e);
    } finally {
      this.opening = null;
      if (this.tour !== tour) this.clear();
      void this.look();
    }
  }

  private render(): void {
    const { state, found, query } = this;
    const everywhere = state?.everywhere === true;
    this.finder.el.classList.toggle("everywhere", everywhere);
    this.hits.el.hidden = !everywhere;
    if (state === null) {
      this.finder.show(null);
      return;
    }
    const open = unlabelled(state);
    const all = everywhere ? state.all : this.photos.count();
    const asked = looksFor(this.finder.search.query());
    this.finder.show({ found, asked, query, all, unlabelled: open, can: open > 0, searchable: state.searchable, everywhere });
  }
}

/** All photos, in "Einstellungen → Kreativ". */
export class AllPhotoLabels {
  private readonly line: LabelLine;
  private active = false;
  private looks = 0;
  /** How many photos there were at the last look. */
  private all = 0;

  constructor(
    private readonly run: LabelRun,
    private readonly showError: (e: unknown) => void,
  ) {
    // Without a way to the settings: this is there.
    this.line = new LabelLine("all-labels", run, { tours: () => null, showError });
    $("photo-labels-all").append(this.line.el, this.line.live);
    run.follow({ draw: () => this.line.draw(), look: () => void this.look() });
  }

  /** "Einstellungen → Kreativ" came into sight, or went. */
  setActive(active: boolean): void {
    // What went on out of sight is not said.
    if (active && !this.active) this.line.show(null);
    this.active = active;
    void this.look();
  }

  private async look(): Promise<void> {
    const look = ++this.looks;
    if (!this.active) return;
    try {
      const state = await this.run.look(null);
      if (state === null || look !== this.looks) return;
      // The run took on those there were.
      if (this.run.busy() && this.all > 0 && state.all > this.all) this.run.photosChanged(null);
      this.all = state.all;
      const open = unlabelled(state);
      $("photo-labels-all").hidden = state.all === 0;
      this.line.show({
        text: openLine({ labelled: state.labelled, unlabelled: open }),
        start: open === 0 ? null : t("labels.start.all"),
      });
    } catch (e) {
      if (look === this.looks) this.showError(e);
    }
  }
}

/** What is known of a photo; one of a folder is another matter than one of a tour. */
async function labelOf(photo: LibraryHit): Promise<PhotoLabel | null> {
  return (await (photo.tour ? photoSearch.label(photo.id) : library.photo(photo))).label;
}

/** Until the label of the new photo is there, the old one leaves its room, so that the photo does not jump. */
function hideLabel(): void {
  $("photo-label").style.visibility = "hidden";
}

function showLabel(label: PhotoLabel | null, other: boolean): void {
  const box = $("photo-label");
  box.style.visibility = "";
  box.hidden = label === null;
  box.replaceChildren(
    ...(label === null ? [] : [make("p", "", label.sentence), make("p", "photo-label-words", label.words.join(" · "))]),
  );
  if (other) box.scrollTop = 0;
}
