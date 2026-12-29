/**
 * The area "Fotos" with its tabs "Alle Fotos" and "Personen" (`PeopleView`).
 * "Alle Fotos": all photos of tours and photo folders. The sidebar holds
 * the search, the source, the period and the line that labels the rest; the
 * grid takes the place of the map. Only in sight it asks the core.
 */
import { library, photoFolders, type FacesState, type FolderTold, type LibraryHit, type LibraryLabelState, type LibraryQuery, type Person } from "./api";
import { FolderList, folderPath, problemLine } from "./folders-logic";
import { button, field, make } from "./gear-form";
import { currentLocale, t } from "./i18n";
import { LibraryGrid } from "./library-grid";
import { LibraryPhoto } from "./library-photo";
import { LibraryTabs } from "./library-tabs";
import {
  durationLine, foundLine, isNarrowed, LibraryFinds, monthNames, Soon, sourceOptions, speakWith, startOf, yearOptions, yearsOf,
} from "./library-logic";
import type { LabelRun } from "./photo-run";
import { LabelLine, PhotoSearch } from "./photo-search";
import { looksFor } from "./photo-search-logic";
import type { PhotoWatch } from "./people-cards";
import { PeopleView } from "./people-view";

speakWith(t, currentLocale);

/** While folders are read or photos are labelled, the photos are asked for again so often at most. */
const AGAIN_MS = 4000;

export interface LibraryHost {
  /** Asks for a photo folder and adds it. */
  addFolder(): Promise<void>;
  confirm(text: string): Promise<boolean>;
  /** Opens "Einstellungen → Kreativ". */
  openSettings(): void;
  /** Opens the tour of a photo and the photo in it. */
  openTour(tour: string, photo: string): void;
  /** The name of a tour as "Touren" shows it. */
  tourName(tour: string): string | null;
  /** Something was stored about persons: others may have a name by now. */
  personsChanged(): void;
  clearMessage(): void;
  showError(e: unknown): void;
}

const $ = <T extends HTMLElement>(id: string): T => document.getElementById(id) as T;

export class LibraryView {
  private readonly search = new PhotoSearch({ changed: () => void this.find() });
  private readonly source = select("library-source");
  private readonly from = select("library-from");
  private readonly to = select("library-to");
  private readonly month = select("library-month");
  private readonly filters = make("div", "library-filters");
  private readonly failed = make("p", "zg-status");
  private readonly empty = make("div", "library-empty");
  private readonly emptyText = make("p", "gear-empty");
  private readonly adder = button("library-add", t("folders.add"), "primary");
  private readonly line: LabelLine;
  private readonly pane = $("library-pane");
  private readonly none = make("p", "library-none");
  private readonly grid: LibraryGrid;
  private readonly photo: LibraryPhoto;
  readonly people: PeopleView;
  /** Takes back that only photos of one person are shown. */
  private readonly personChip = button("library-person", "");
  private person: { id: string; name: string } | null = null;
  private readonly tabs = new LibraryTabs(() => this.arrange());
  /** The area is in sight, whichever tab; `active`: "Alle Fotos" is. */
  private open = false;
  /** Opened from "Personen", as that photo is none of the grid. */
  private fromPeople: PhotoWatch | null = null;
  /** There may be other photos of a person while one of them is in large: it stays, whoever is on it now. */
  private waits = false;
  private readonly folders = new FolderList(photoFolders.list, () => this.foldersChanged());
  private readonly finds = new LibraryFinds(library.find);
  private readonly again = new Soon(AGAIN_MS, () => this.look(true));
  private state: LibraryLabelState | null = null;
  private active = false;
  /** Only the newest answer counts. */
  private looks = 0;

  constructor(
    private readonly run: LabelRun,
    private readonly host: LibraryHost,
  ) {
    this.line = new LabelLine("library-labels", run, {
      tours: () => "library",
      openSettings: () => host.openSettings(),
      showError: (e) => host.showError(e),
      focusLost: () => this.search.focus(),
    });
    this.grid = new LibraryGrid($("library-scroll"), {
      open: (hit) => this.openPhoto(hit, null),
      focusLost: () => this.focusTop(),
    });
    this.photo = new LibraryPhoto(this.pane, [$("library-scroll"), $("people-pane")], {
      neighbour: (hit, by) => (this.fromPeople ? null : this.grid.neighbour(hit, by)),
      shown: (hit) => this.fromPeople ?? void this.grid.reach(hit),
      pictured: () => this.fromPeople?.seen(),
      closed: (focus) => {
        const { fromPeople } = this;
        this.fromPeople = null;
        if (fromPeople) fromPeople.closed(focus);
        else if (focus) this.grid.focusCurrent();
        if (this.waits && this.active) this.again.soon();
        this.waits = false;
      },
      gone: () => {
        if (this.holds(this.query())) this.photo.close(true);
        this.again.soon();
      },
      openTour: (tour, photo) => host.openTour(tour, photo),
      tourName: (tour) => host.tourName(tour),
      nameOf: (hit) => (this.fromPeople ? t("library.large") : this.grid.nameOf(hit)),
      store: (face, run) => this.people.storeOf(face, run),
      clearMessage: () => host.clearMessage(),
      showError: (e) => host.showError(e),
    });
    this.people = new PeopleView($("people-pane"), $("people"), {
      show: (person) => this.showPerson(person),
      personChanged: (id, now) => {
        if (this.person?.id === id) this.person = now;
      },
      stored: () => host.personsChanged(),
      openPhoto: (hit, watch) => this.openPhoto(hit, watch),
      confirm: (text) => host.confirm(text),
      clearMessage: () => host.clearMessage(),
      showError: (e) => host.showError(e),
    });
    this.personChip.addEventListener("click", () => {
      this.person = null;
      void this.find();
      this.search.focus();
    });
    this.failed.dataset.state = "error";
    this.failed.setAttribute("role", "status");
    this.none.hidden = true;
    this.pane.append(this.none);
    this.empty.append(this.emptyText, this.adder);
    this.adder.addEventListener("click", () => void this.addFolder());
    const period = make("div", "library-period");
    period.append(field(t("library.from"), this.from), field(t("library.to"), this.to), field(t("library.month"), this.month));
    this.filters.append(field(t("library.source"), this.source), period);
    fill(this.month, [["", t("library.month.any")], ...monthNames().map((name, i): [string, string] => [String(i + 1), name])]);
    this.source.addEventListener("change", () => void this.find());
    this.month.addEventListener("change", () => void this.find());
    // The two ends never cross: the other one comes along.
    for (const [changed, other] of [[this.from, this.to], [this.to, this.from]] as const) {
      changed.addEventListener("change", () => {
        if (this.from.value !== "" && this.to.value !== "" && Number(this.from.value) > Number(this.to.value)) other.value = changed.value;
        void this.find();
      });
    }
    $("library").append(this.personChip, this.search.el, this.filters, this.failed, this.line.el, this.line.live, this.empty);
    this.reset();
    run.follow({
      draw: () => this.line.draw(),
      look: () => {
        this.photo.again();
        void this.look(false);
      },
    });
  }

  /** The area came into sight, or went. The tab, what is looked for, and how far it was scrolled, stay. */
  setActive(open: boolean): void {
    this.open = open;
    this.pane.hidden = !open;
    this.arrange();
  }

  private arrange(): void {
    const all = this.tabs.now === "all";
    $("library").hidden = $("library-scroll").hidden = !all;
    $("people").hidden = all;
    // One that was opened from the other tab, or before the area went.
    if (this.fromPeople !== null && (all || !this.open)) this.photo.close(false);
    this.people.setActive(this.open && !all);
    this.setAllActive(this.open && all);
  }

  /** `watch`: `null` for one of the grid. */
  private openPhoto(hit: LibraryHit, watch: PhotoWatch | null): void {
    this.fromPeople = watch;
    this.photo.open(hit);
  }

  /** All photos of a person: nothing else that was looked for narrows them. */
  private showPerson({ id, name }: Person): void {
    this.clearQuery();
    this.person = { id, name };
    this.drawPerson();
    this.tabs.show("all");
    this.personChip.focus({ preventScroll: true });
  }

  private clearQuery(): void {
    this.search.reset();
    this.source.value = "all";
    this.from.value = this.to.value = this.month.value = "";
    this.person = null;
    this.drawPerson();
  }

  /** `faces:run`. */
  facesTold(state: FacesState): void {
    this.people.facesTold(state);
    this.photo.facesTold(state);
    if (!this.active || this.person === null || state.running !== null) return;
    // Others may be on the photos of a person by now.
    this.again.soon();
  }

  /** "Alle Personendaten löschen": nobody is known any more. */
  peopleForgotten(): void {
    this.person = null;
    this.photo.reset();
    this.people.reset();
  }

  /** "Alle Fotos" came into sight, or went. */
  private setAllActive(active: boolean): void {
    if (active === this.active) return;
    this.active = active;
    this.again.drop();
    // What went on out of sight is not said.
    this.line.show(null);
    this.line.live.textContent = "";
    if (!active) {
      this.photo.close(false);
      return;
    }
    this.state = null;
    // At once, before anything is drawn: hidden, it was not scrolled.
    this.grid.layout();
    void this.folders.refresh();
    void this.look(true);
  }

  /** `library:reading`. */
  told(told: FolderTold): void {
    if (!this.active) return;
    this.folders.told(told);
    this.again.soon();
  }

  /** Photos of tours may have come or gone. */
  toursChanged(): void {
    if (this.active) this.again.soon();
  }

  /** Another account is open, or none: nothing of the last one stays. */
  reset(): void {
    this.looks++;
    this.again.drop();
    this.finds.reset();
    this.state = null;
    this.clearQuery();
    // With the focus in it that goes to something that is always there.
    this.photo.reset();
    this.people.reset();
    this.grid.reset();
    this.folders.reset();
    this.drawYears(null);
    this.render();
    this.line.live.textContent = "";
    if (!this.active) return;
    void this.folders.refresh();
    void this.look(true);
  }

  private async addFolder(): Promise<void> {
    await this.host.addFolder();
    if (!this.active) return;
    await this.folders.refresh();
    this.again.soon();
  }

  private query(): LibraryQuery {
    const source = this.source.value;
    return {
      ...this.search.query(),
      source: source === "all" || source === "tours" ? source : { folder: source },
      years: yearsOf(this.from.value, this.to.value),
      month: this.month.value === "" ? null : Number(this.month.value),
      person: this.person?.id ?? null,
    };
  }

  /** The state of the labels, and with `find` the photos beside it: whatever comes first is shown first. */
  private async look(find: boolean): Promise<void> {
    if (!this.active) return;
    await Promise.all([this.lookAtLabels(find), find ? this.find() : null]);
  }

  /** `finds`: the photos are asked for already. */
  private async lookAtLabels(finds: boolean): Promise<void> {
    const look = ++this.looks;
    // What is wrong with the library the photos tell.
    const state = await this.run.lookLibrary().catch(() => null);
    if (look !== this.looks || !this.active) return;
    this.state = state;
    // The run is over: before the line, so that both are of the same labels.
    if (!finds && !this.run.busy()) {
      await this.find();
      if (this.waits) this.render();
      return;
    }
    this.render();
    // New labels, new hits.
    if (!finds && looksFor(this.query())) this.again.soon();
  }

  private async find(): Promise<void> {
    if (!this.active) return;
    this.drawPerson();
    const query = this.query();
    // The grid is asked for again once the photo is closed.
    if (this.holds(query)) {
      this.hold();
      return;
    }
    const answer = await this.finds.ask(query);
    if (answer === null) return;
    // It was opened meanwhile.
    if (!answer.fresh && this.holds(query)) {
      this.hold();
      return;
    }
    const { found } = this.finds;
    if (found !== null) this.drawYears(found.years);
    this.grid.show(found?.months ?? [], answer.fresh);
    // After the grid, which takes the focus back.
    if (this.fromPeople === null) this.photo.follow(answer.fresh, (hit) => this.grid.has(hit));
    this.render();
  }

  /** A photo of a person is in large, and nothing else is looked for: after "Das ist nicht Emma" it is none of theirs, but must not close under the user's hands. */
  private holds(query: LibraryQuery): boolean {
    return this.photo.isOpen && this.fromPeople === null && this.person !== null && !this.finds.isFresh(query);
  }

  /** The photo stays, unless it is gone: then it closes itself. */
  private hold(): void {
    this.waits = true;
    this.photo.again();
  }

  private drawPerson(): void {
    this.personChip.hidden = this.person === null;
    const name = this.person?.name ?? "";
    this.personChip.textContent = name === "" ? "" : t("library.person", { name });
    this.personChip.setAttribute("aria-label", t("library.person.remove", { name }));
  }

  private foldersChanged(): void {
    const { folders, failed } = this.folders;
    if (failed !== null) {
      // They are still there, only not known now.
      this.render();
      return;
    }
    const chosen = this.source.value;
    fill(this.source, sourceOptions(folders && folders.map((folder) => ({ id: folder.id, path: folderPath(folder) }))));
    // The chosen one is gone.
    if (this.source.value !== chosen) {
      this.source.value = "all";
      void this.find();
    }
    this.render();
  }

  private drawYears(years: [number, number] | null): void {
    for (const choice of [this.from, this.to]) {
      const all = yearOptions(years, choice.value).map((year): [string, string] => [String(year), String(year)]);
      fill(choice, [["", t("library.year.any")], ...all]);
    }
  }

  private render(): void {
    const { state, run } = this;
    const { found, query, failed } = this.finds;
    const looks = query !== null && looksFor(query);
    const narrowed = query !== null && isNarrowed(query);
    const nothing = found !== null && failed === null && !looks && !narrowed && found.total === 0;
    const focused = document.activeElement;
    this.failed.hidden = failed === null || failed === "not_signed_in";
    this.failed.textContent = this.failed.hidden ? "" : problemLine(failed!, "library.problem");
    this.empty.hidden = !nothing;
    const reading = this.folders.folders?.some((folder) => folder.reading !== null) === true;
    this.emptyText.textContent = t(reading ? "library.reading" : "library.empty");
    this.adder.hidden = reading;
    this.search.el.hidden = this.filters.hidden = nothing;
    const count = found?.months.reduce((sum, { photos }) => sum + photos.length, 0) ?? 0;
    this.none.hidden = found === null || nothing || count > 0;
    this.none.textContent = this.none.hidden ? "" : t("labels.found.none");
    if (focused instanceof HTMLElement && focused.closest("#view-photos") && focused.getClientRects().length === 0) this.focusTop();
    if (found === null || query === null || nothing) {
      this.line.show(null);
      return;
    }
    const open = state === null ? 0 : state.all - state.labelled;
    // Else the progress of the run says what is open.
    const unlabelled = run.busy() && run.covers("library") ? 0 : found.unlabelled;
    this.line.show({
      text: foundLine({ looks, found: count, total: found.total, unlabelled, away: narrowed ? 0 : (state?.away ?? 0) }),
      start: startOf(open, query),
      away: (state?.away ?? 0) > 0,
      before: durationLine(open, state?.seconds_each ?? 0),
      query: looks || narrowed ? JSON.stringify(query) : "",
    });
  }

  /** Something that is there: the search, or without any photo the button for a folder. */
  private focusTop(): void {
    if (!this.active) $("rail-photos").focus({ preventScroll: true });
    else if (!this.search.el.hidden) this.search.focus();
    else if (!this.empty.hidden && !this.adder.hidden) this.adder.focus({ preventScroll: true });
    else $("rail-photos").focus({ preventScroll: true });
  }
}

function select(id: string): HTMLSelectElement {
  const made = make("select");
  made.id = id;
  return made;
}

/** Other options only if they are others, so that an open list stays open; the chosen one stays, if it is still there. */
function fill(choice: HTMLSelectElement, options: [string, string][]): void {
  const now = [...choice.options];
  if (now.length === options.length && options.every(([value, text], i) => now[i]!.value === value && now[i]!.text === text)) return;
  const chosen = choice.value;
  choice.replaceChildren(
    ...options.map(([value, text]) => {
      const option = make("option", "", text);
      option.value = value;
      return option;
    }),
  );
  choice.value = options.some(([value]) => value === chosen) ? chosen : options[0]![0];
}
