/**
 * The photo calendars of the area "Kreativ": what a calendar has beyond
 * `creative-work.ts`. The way to a new one is `calendar-new.ts`; a finished one lies
 * open in place of the map (`calendar-pages.ts`), beside it what can be changed
 * (`calendar-edit.ts`) and its birthdays, holidays and hints (`calendar-panel.ts`).
 */
import { save } from "@tauri-apps/plugin-dialog";
import type { BarAction } from "./action-bar";
import { calendarPageUrl, calendars, people, type CalendarAsked, type CalendarEntry, type OpenCalendar, type RunningCalendar } from "./api";
import { isGone } from "./books-logic";
import { Birthdays } from "./calendar-birthdays";
import { CopyDialog } from "./calendar-copy";
import { DayList, speakWith as speakOfDays } from "./calendar-days";
import { CalendarEditor } from "./calendar-edit";
import { calendarKind, speakWith as speakOfEdits } from "./calendar-edit-logic";
import { askedAgain, calendarFacts, calendarTitle, progressText, speakWith } from "./calendar-logic";
import { CalendarNew } from "./calendar-new";
import { CalendarPages, type MadeWork } from "./calendar-pages";
import { CalendarPanel } from "./calendar-panel";
import { CalendarPdf } from "./calendar-pdf";
import type { CreativeList } from "./creative-list";
import { WorkView, type WorkHost } from "./creative-work";
import { currentLocale, t } from "./i18n";
import type { FlushResult } from "./notes";
import { codeOf, PageEdits } from "./page-edits";
import type { Section } from "./shell";

export interface CalendarHost extends WorkHost {
  /** Its text for the user, to be shown elsewhere. */
  describeError(e: unknown): string;
}

/** Pixels of a cover in the list: the least the core draws (`calendar://`). */
const COVER_PX = 200;

speakWith(t, currentLocale);
speakOfDays(t, currentLocale);
speakOfEdits(t, currentLocale);

/** The calendars of the core. */
const core = {
  overview: async () => {
    const { calendars: entries, running } = await calendars.overview();
    return { entries, running };
  },
  remarks: async (id: string) => (await calendars.open(id)).remarks,
  cancel: calendars.cancel,
  resume: calendars.resume,
  delete: calendars.delete,
};

/** The calendar with its sheets, or `null` while it is not finished. */
const madeOf = (calendar: OpenCalendar): MadeWork | null => (calendar.made === null ? null : { entry: calendar.entry, undo: calendar.undo, made: calendar.made });

export class CalendarView extends WorkView<CalendarEntry, RunningCalendar, OpenCalendar> {
  /** For the self-test only: where to save a file of this name, instead of the dialog. */
  autoSave: ((name: string) => string | null) | null = null;

  /** The text of an error for the user, which is logged with it. */
  private readonly describe: (e: unknown) => string;
  private readonly days: DayList;
  private readonly birthdays: Birthdays;
  private readonly newCalendar: CalendarNew;
  private readonly pages: CalendarPages;
  private readonly panel: CalendarPanel;
  private readonly pdf: CalendarPdf;
  /** All that answers with a calendar goes through it, one after the other. */
  private readonly edits: PageEdits<OpenCalendar>;
  private readonly editor: CalendarEditor;
  private readonly copyDialog: CopyDialog;
  /** Counts the accounts. */
  private accounts = 0;
  /** What was said of a change to who had left its calendar. */
  private elsewhere = "";

  constructor(
    private readonly works: CreativeList,
    host: CalendarHost,
  ) {
    super("calendar", "creative-calendar", "creative-calendar-new", core, works, host);
    // Not that a calendar is gone or its account closed: the page shows that already, or is about to.
    const showError = (e: unknown): void => {
      if (!isGone(e)) host.showError(e);
    };
    this.describe = (e) => host.describeError(e);
    this.edits = new PageEdits<OpenCalendar>({
      open: calendars.open,
      changed: (calendar) => this.calendarChanged(calendar),
      reread: (changed) => this.editor.follow(changed),
      failed: (e, calendar, reopened) => this.notChanged(e, calendar, reopened),
      gone: isGone,
      outdated: calendarKind.outdated,
    });
    this.days = new DayList({
      read: () => calendars.preset(),
      write: (preset) => calendars.setPreset(preset),
      changed: () => {
        this.birthdays.render();
        this.newCalendar.daysRead();
      },
      failed: (e) => isGone(e) || this.birthdays.failed(e),
    });
    this.birthdays = new Birthdays(this.days, {
      persons: async () => (await people.overview()).persons,
      stored: () => void this.readAgain().catch(showError),
      describeError: (e) => host.describeError(e),
      showError,
    });
    this.newCalendar = new CalendarNew(this.days, this.birthdays, {
      created: (id) => {
        // What was wrong before is not any more.
        host.showMessage("");
        void this.created(id);
      },
      log: (e) => void host.describeError(e),
      showError,
    });
    this.panel = new CalendarPanel(this.birthdays, {
      store: (id, change) => this.editor.store(id, change),
    });
    this.editor = new CalendarEditor({
      edits: this.edits,
      el: this.panel.edit,
      title: this.panel.title,
      chosen: (label) => this.panel.choose(label),
      goTo: (at) => this.pages.goTo(at),
      moved: (at) => this.pages.moved(at),
      showError,
    });
    this.pages = new CalendarPages({
      overlay: this.editor.spots.el,
      turned: (work, at) => {
        this.panel.show(work, at);
        this.editor.show(work, at);
      },
      seen: (work, at) => this.editor.seen(work, at),
      mayTurn: () => this.editor.mayTurn(),
      closed: () => this.editor.close(),
    });
    this.copyDialog = new CopyDialog({ copy: (id, title) => this.copy(id, title), describeError: (e) => host.describeError(e) });
    this.pdf = new CalendarPdf({
      work: () => (this.hasPages() ? (this.shown?.entry ?? null) : null),
      unstored: (id) => this.editor.unstored(id),
      choose: async (name) =>
        this.autoSave ? this.autoSave(name) : save({ defaultPath: name, filters: [{ name: t("dialog.pdf"), extensions: ["pdf"] }] }),
      showMessage: (text) => host.showMessage(text),
      showError: (e) => host.showError(e),
    });
    document.getElementById("calendars-new")!.addEventListener("click", () => this.begin(null));
    // "Einstellungen → Kreativ" has the list, too.
    document.getElementById("creative-days")!.append(this.birthdays.line("creative-days-open"));
  }

  private begin(asked: CalendarAsked | null): void {
    const why = this.works.whyBusy();
    if (why !== "") {
      this.host.show("creative");
      this.host.showMessage(why);
      return;
    }
    this.host.show("creative-calendar-new");
    void this.newCalendar.open(asked);
  }

  arrange(): void {
    const work = this.hasPages() && this.shown ? madeOf(this.shown) : null;
    if (work !== null) this.pages.show(work);
    else this.pages.close();
  }

  override setActive(section: Section): void {
    super.setActive(section);
    if (section === "creative-models") void this.days.refresh();
  }

  override reset(): void {
    super.reset();
    this.copyDialog.reset();
    this.newCalendar.reset();
    this.birthdays.reset();
    this.days.reset();
  }

  override async refresh(): Promise<void> {
    // Its line is in sight there, also when the account changes.
    if (this.host.current() === "creative-models") void this.days.refresh();
    await super.refresh();
  }

  /** The list of birthdays is another one: the open calendar may not have it yet. */
  private async readAgain(): Promise<void> {
    const { opens } = this;
    if (!this.hasPages() || this.shown === null) return;
    const calendar = await this.edits.read(this.shown.entry.id);
    // An answer to a change that is under way tells it too, and is newer.
    if (opens === this.opens && this.hasPages() && !this.panel.busy) this.calendarChanged(calendar);
  }

  private calendarChanged(calendar: OpenCalendar): void {
    const { shown } = this;
    this.changed(calendar);
    // Only another look makes a PDF out of date, not that the list is another one.
    const looks = (of: OpenCalendar | null) => of?.made?.pages.map(({ key }) => key).join();
    if (shown?.entry.id === calendar.entry.id && looks(shown) !== looks(calendar)) this.pdf.changed(calendar.entry.id);
  }

  protected read(id: string): Promise<OpenCalendar> {
    return this.edits.read(id);
  }

  protected progressOf({ stage, done, total }: RunningCalendar): string {
    return progressText(stage, done, total);
  }

  protected titleOf(entry: CalendarEntry): string {
    return calendarTitle(entry);
  }

  protected orderedTitle({ asked }: OpenCalendar): string {
    return asked.order.title;
  }

  protected factsOf(entry: CalendarEntry): string {
    return calendarFacts(entry);
  }

  protected coverUrl(id: string, key: string): string {
    return calendarPageUrl(id, 0, key, COVER_PX);
  }

  protected actions({ asked, entry, made }: OpenCalendar): BarAction[] {
    const label = t("books.again");
    if (made === null) return [{ id: "again", label, run: () => this.begin(asked) }];
    return [{ id: "again", label, run: () => void this.again(entry.id) }, { id: "copy", label: t("calendars.copy"), run: () => this.askCopy(entry.id) }];
  }

  /** The form for another one, with what this one has by now: a change under way is waited for. One that is not made is told here. */
  private async again(id: string): Promise<void> {
    if ((await this.editor.unstored(id)) !== null) return;
    if (this.hasPages() && this.shown?.entry.id === id) this.begin(askedAgain(this.shown));
  }

  private askCopy(id: string): void {
    this.editor.commit();
    this.copyDialog.open(id, this.shown?.entry.title ?? "");
  }

  private async copy(id: string, title: string): Promise<void> {
    const { accounts } = this;
    await this.edits.settled(id);
    const copy = await calendars.copy(id, title);
    if (accounts !== this.accounts) return;
    const named = this.titleOf(copy.entry);
    try {
      await this.open(copy.entry.id);
    } catch (e) {
      // It is made all the same: told as an error of copying, it would be made once more.
      this.describe(e);
      if (accounts === this.accounts) this.editor.tell(t("calendars.copy.unopened", { title: named }), true);
      return;
    }
    if (accounts === this.accounts) this.editor.tell(t("calendars.copy.done", { title: named }));
  }

  // --- what is said of the changes ----------------------------------------------------

  private notChanged(e: unknown, { entry }: OpenCalendar, reopened: boolean): void {
    const text = this.describe(e);
    const there = this.hasPages() && this.shown?.entry.id === entry.id;
    if (there) this.editor.tell(reopened && codeOf(e) === calendarKind.outdated ? `${text} ${t("calendars.edit.reopened")}` : text, true);
    else {
      this.elsewhere = t("calendars.edit.elsewhere", { title: this.titleOf(entry), text });
      this.host.showMessage(this.elsewhere, "error");
    }
  }

  /** Like `BooksView.flush`: the changes of calendars on their way, and what is being typed. */
  flush(timeoutMs: number): Promise<FlushResult> {
    this.editor.commit();
    return this.edits.flush(timeoutMs);
  }

  newEdits(): number {
    return this.editor.newEdits();
  }

  protected opened(_calendar: OpenCalendar, other: boolean): void {
    // Who is back has seen it.
    if (this.elsewhere !== "" && document.getElementById("message")!.textContent === this.elsewhere) this.host.showMessage("");
    this.elsewhere = "";
    if (other) this.pdf.clear();
    void this.days.refresh();
  }

  protected forget(id?: string): void {
    this.pdf.stop(id);
    this.edits.forget(id);
    if (id === undefined || this.shown?.entry.id === id) this.editor.forget();
    if (id !== undefined) return;
    this.accounts++;
    this.pages.forget();
    this.panel.reset();
  }
}
