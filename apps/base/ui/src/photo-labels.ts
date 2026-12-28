/**
 * What the photos of a tour show: the search above them in the tab
 * "Fotos", the label in the large view, and "Fotos einordnen" for all
 * photos in "Einstellungen → Kreativ". Only what is in sight asks the core.
 */
import { photoSearch, type LabelState, type PhotoLabel, type TrackDetail } from "./api";
import { make } from "./gear-form";
import { t } from "./i18n";
import type { LabelRun } from "./photo-run";
import { LabelLine, PhotoFinder } from "./photo-search";
import { looksFor, openLine, ShownLabel, type Query } from "./photo-search-logic";
import type { PhotoStrip } from "./photos";
import { isFlight } from "./tour-filter";
import type { ToursPanel } from "./tours";

export interface PhotoLabelsHost {
  openSettings(): void;
  showError(e: unknown): void;
}

const $ = <T extends HTMLElement>(id: string): T => document.getElementById(id) as T;

/** Photos of these tours, or of all, that have no label but could get one. */
const unlabelled = ({ labelled, all }: LabelState): number => all - labelled;

/** The photos of the open tour. */
export class TourPhotoLabels {
  private readonly finder: PhotoFinder;
  private readonly label: ShownLabel;
  /** The open tour, if it has photos that can be labelled. */
  private tour: string | null = null;
  /** Its photos, and whether their files are on this computer. */
  private known = new Map<string, boolean>();
  private state: LabelState | null = null;
  /** How many photos fit; `null`: nothing is looked for. */
  private found: number | null = null;
  /** What `found` was asked with. */
  private query: Query = { text: "", shows: null };
  private active = false;
  /** Only the newest answer counts. */
  private looks = 0;
  private finds = 0;

  constructor(
    tours: ToursPanel,
    private readonly photos: PhotoStrip,
    private readonly run: LabelRun,
    private readonly host: PhotoLabelsHost,
  ) {
    this.finder = new PhotoFinder("tour-labels", $("tab-photos"), run, {
      changed: () => void this.find(),
      tours: () => (this.tour === null ? [] : [this.tour]),
      openSettings: () => host.openSettings(),
      showError: (e) => host.showError(e),
    });
    this.finder.el.id = "photo-finder";
    $("photo-finder").replaceWith(this.finder.el);
    this.label = new ShownLabel({ ask: photoSearch.label, wait: hideLabel, show: showLabel });
    photos.onLarge((id) => this.label.of(id));
    run.follow({
      draw: () => this.render(),
      look: () => {
        this.label.again();
        void this.look();
      },
    });
    tours.onSelect((detail) => this.selected(detail));
  }

  /** "Touren" came into sight, or went. */
  setActive(active: boolean): void {
    if (active === this.active) return;
    this.active = active;
    void this.look();
  }

  /** Another tour is open, or this one was read anew. */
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
      this.clear();
      this.render();
    } else if (tour !== null) {
      // The run does not know those that came, nor those whose file came.
      if ([...photos].some(([id, here]) => here && !before.get(id))) this.run.photosChanged([tour]);
      if ([...photos.keys()].some((id) => !before.has(id))) {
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
      const state = await this.run.look([tour]);
      if (state === null || look !== this.looks) return;
      this.state = state;
      if (state.labelled === 0) this.clear();
      // Before the line, so that both are of the same labels.
      else await this.find();
      if (look === this.looks) this.render();
    } catch (e) {
      if (look === this.looks) this.host.showError(e);
    }
  }

  private async find(): Promise<void> {
    const { tour } = this;
    const query = this.finder.search.query();
    const find = ++this.finds;
    if (tour === null) return;
    if (!looksFor(query)) {
      this.found = null;
      this.photos.showOnly(null);
      this.render();
      return;
    }
    try {
      const { found } = await photoSearch.find(query, { tours: [tour] });
      if (find !== this.finds) return;
      this.found = this.photos.showOnly(new Set(found.map(({ media }) => media)));
      this.query = query;
      this.render();
    } catch (e) {
      if (find === this.finds) this.host.showError(e);
    }
  }

  private render(): void {
    const { state, found, query } = this;
    if (state === null) {
      this.finder.show(null);
      return;
    }
    const open = unlabelled(state);
    this.finder.show({ found, query, all: this.photos.count(), unlabelled: open, can: open > 0, searchable: state.labelled > 0 });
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
