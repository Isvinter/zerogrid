/**
 * What the photos of a tour show: the search in the tab "Fotos" with the line
 * below the photos, the label in the large view, and "Fotos einordnen" for all
 * photos in "Einstellungen → Kreativ". Only what is in sight asks the core.
 */
import { photoSearch, type LabelState, type PhotoLabel } from "./api";
import { make } from "./gear-form";
import { t } from "./i18n";
import type { LabelRun } from "./photo-run";
import { LabelLine, PhotoSearch } from "./photo-search";
import { countLine, looksFor, openLine, ShownLabel } from "./photo-search-logic";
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
  private readonly search: PhotoSearch;
  private readonly line: LabelLine;
  private readonly label: ShownLabel;
  /** The open tour, if it has photos that can be labelled. */
  private tour: string | null = null;
  private state: LabelState | null = null;
  /** How many photos fit; `null`: nothing is looked for. */
  private found: number | null = null;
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
    this.search = new PhotoSearch({ changed: () => void this.find() });
    this.line = new LabelLine("tour-labels", run, {
      tours: () => (this.tour === null ? [] : [this.tour]),
      openSettings: () => host.openSettings(),
      showError: (e) => host.showError(e),
      focusLost: () => {
        if (!$("photo-search").hidden) this.search.focus();
      },
    });
    $("photo-search").append(this.search.el);
    this.line.el.id = "photo-labels";
    $("photo-labels").replaceWith(this.line.el);
    this.label = new ShownLabel({ ask: photoSearch.label, wait: hideLabel, show: showLabel });
    photos.onLarge((id) => this.label.of(id));
    run.follow({
      draw: () => this.render(),
      look: () => {
        this.label.again();
        void this.look();
      },
    });
    tours.onSelect((detail) => {
      const tour = detail !== null && !isFlight(detail.record) && photos.count() > 0 ? detail.record.id : null;
      if (tour !== this.tour) {
        this.tour = tour;
        this.state = null;
        this.clear();
        this.render();
      }
      void this.look();
    });
  }

  /** "Touren" came into sight, or went. */
  setActive(active: boolean): void {
    if (active === this.active) return;
    this.active = active;
    void this.look();
  }

  /** Nothing is looked for any more: all photos are there. */
  private clear(): void {
    this.finds++;
    this.search.reset();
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
    const query = this.search.query();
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
      this.render();
    } catch (e) {
      if (find === this.finds) this.host.showError(e);
    }
  }

  private render(): void {
    const { state, tour, run } = this;
    const open = state === null ? 0 : unlabelled(state);
    const row = $("photo-search");
    const hidden = state === null || state.labelled === 0;
    if (row.hidden !== hidden) keepPlace($("tab-photos"), () => (row.hidden = hidden));
    // Else the progress of the run says what is open.
    const told = tour === null || (run.busy() && run.covers([tour])) ? 0 : open;
    const count = hidden ? "" : countLine(this.found, this.photos.count(), told);
    this.line.show({ text: count, start: open === 0 ? null : t(hidden ? "labels.start" : "labels.start.rest") });
  }
}

/** All photos, in "Einstellungen → Kreativ". */
export class AllPhotoLabels {
  private readonly line: LabelLine;
  private active = false;
  private looks = 0;

  constructor(
    private readonly run: LabelRun,
    private readonly showError: (e: unknown) => void,
  ) {
    // Without a way to the settings: this is there.
    this.line = new LabelLine("all-labels", run, { tours: () => null, showError });
    $("photo-labels-all").append(this.line.el);
    run.follow({ draw: () => this.line.draw(), look: () => void this.look() });
  }

  /** "Einstellungen → Kreativ" came into sight, or went. */
  setActive(active: boolean): void {
    this.active = active;
    void this.look();
  }

  private async look(): Promise<void> {
    const look = ++this.looks;
    if (!this.active) return;
    try {
      const state = await this.run.look(null);
      if (state === null || look !== this.looks) return;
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

/** What comes or goes above `el` does not move it, if the sidebar is scrolled; else it is to be seen. */
function keepPlace(el: HTMLElement, change: () => void): void {
  const sidebar = $("sidebar");
  const before = el.getBoundingClientRect().top;
  change();
  if (sidebar.scrollTop > 0) sidebar.scrollTop += el.getBoundingClientRect().top - before;
}

/** Until the label of the new photo is there, the old one leaves its room, so that the photo does not jump. */
function hideLabel(): void {
  $("photo-label").style.visibility = "hidden";
}

function showLabel(label: PhotoLabel | null): void {
  const box = $("photo-label");
  box.style.visibility = "";
  box.hidden = label === null;
  box.replaceChildren(
    ...(label === null ? [] : [make("p", "", label.sentence), make("p", "photo-label-words", label.words.join(" · "))]),
  );
  box.scrollTop = 0;
}
