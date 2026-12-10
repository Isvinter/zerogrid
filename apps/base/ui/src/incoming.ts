/**
 * What devices send to Base: the message for a received tour or flight (with
 * "Anzeigen"), the questions about them (above the list in "Touren") and the
 * events that lead to both. Typed text, the selection and the map are the
 * business of `ToursPanel.received`; nothing here takes the focus.
 */
import { api, events, type TransferEvent, type TransferQuestion } from "./api";
import { t } from "./i18n";
import type { FlushResult } from "./notes";
import { clock, day, type ToursPanel } from "./tours";

/** What a message can offer besides its text. */
export interface MessageAction {
  label: string;
  /** `stillShown` tells if the message is still the one on the page. */
  run: (stillShown: () => boolean) => void | Promise<void>;
}

/** What this needs from the page around it. */
export interface IncomingHost {
  showMessage(text: string, kind?: "info" | "error", action?: MessageAction): void;
  showError(e: unknown): void;
  /** The text for the code of an error, if there is one. */
  errorText(code: string): string | null;
  /** Shows the "Touren" section. */
  showTours(): void;
  /** Scrolls to the question "Derselbe Flug?" about this recording; `false` if there is none. */
  revealFlightQuestion(recording: string): boolean;
  /** Saves an open note; see `NotesTab.flush`. */
  saveNote(): Promise<FlushResult | "refused">;
}

const $ = <T extends HTMLElement>(id: string): T => document.getElementById(id) as T;

/** When a flight began, as the flight log shows it. */
const flightDate = (ms: number) => `${day(ms)}, ${clock(ms)}`;

type FlightReceived = Extract<TransferEvent, { kind: "flight_received" }>;

/** A question on the page. */
interface Entry {
  item: HTMLLIElement;
  buttons: HTMLButtonElement[];
  /** Its answer is being sent, or was stored. */
  busy: boolean;
  /** The number of the last read that began before the answer was stored; `null` until then. */
  answered: number | null;
}

export class IncomingPanel {
  /** Events are handled one after the other, whatever one of them comes to. */
  private queue: Promise<void> = Promise.resolve();
  private readonly entries = new Map<string, Entry>();
  /** Counts the reads of the questions: only the newest one counts. */
  private reads = 0;
  /** The last read failed: the next event tries again. */
  private readFailed = false;

  constructor(
    private readonly tours: ToursPanel,
    private readonly host: IncomingHost,
  ) {}

  /**
   * Follows the events first, then reads the questions, so that none is lost.
   * Failing to follow is shown, and the questions are read all the same.
   */
  async start(): Promise<void> {
    try {
      await events.onTransfer((event) => this.onEvent(event));
    } catch (e) {
      this.host.showError(e);
    }
    // What was received before the events were followed is not in the list yet.
    await this.tours.refresh().catch((e) => this.host.showError(e));
    await this.readQuestions();
  }

  /** Another account is open, or none: its questions, and no message of the last one. */
  async accountChanged(): Promise<void> {
    this.queue = Promise.resolve();
    await this.readQuestions();
  }

  private onEvent(event: TransferEvent): void {
    if (event.kind === "questions" || event.kind === "failed" || this.readFailed) void this.readQuestions();
    if (event.kind === "received" || event.kind === "flight_received" || event.kind === "failed") {
      this.queue = this.queue.then(() => this.handle(event)).catch((e) => this.host.showError(e));
    }
  }

  private async handle(event: TransferEvent): Promise<void> {
    if (event.kind === "received") {
      await this.tours.received(event.track_id);
      this.showReceived(event);
    } else if (event.kind === "flight_received") {
      // A recording without a flight is only in the questions of the list.
      if (event.flight === null) await this.tours.refresh();
      else await this.tours.received(event.flight);
      this.showFlightReceived(event);
    } else if (event.kind === "failed") {
      const reason = this.host.errorText(event.code);
      const text = t("incoming.failed", { device: event.device });
      this.host.showMessage(reason === null ? text : `${text} · ${reason}`, "error");
    }
  }

  /** The most recent tour is the one the message shows. */
  private showReceived(event: Extract<TransferEvent, { kind: "received" }>): void {
    // Deleted since: nothing to show.
    const title = this.tours.titleOf(event.track_id);
    if (title === null) return;
    const parts = [t(event.is_new ? "incoming.received" : "incoming.updated", { name: event.name ?? title, device: event.device })];
    if (event.missing > 0) {
      parts.push(event.missing === 1 ? t("incoming.missing.one") : t("incoming.missing.many", { count: event.missing }));
    }
    this.host.showMessage(parts.join(" · "), "info", {
      label: t("incoming.show"),
      run: (stillShown) => this.open(event.track_id, stillShown),
    });
  }

  private showFlightReceived(event: FlightReceived): void {
    const { flight, recording } = event;
    // Deleted since: nothing to show.
    if (flight !== null && !this.tours.knows(flight)) return;
    const text = t("incoming.flight_received", { date: flightDate(event.start_ms), device: event.device });
    this.host.showMessage(text, "info", {
      label: t("incoming.show"),
      run: (stillShown) => (flight === null ? this.showQuestion(recording) : this.open(flight, stillShown, true)),
    });
  }

  /** "Anzeigen" of a recording that waits: the question "Derselbe Flug?" above the flights. */
  private showQuestion(recording: string): void {
    this.host.showTours();
    this.host.revealFlightQuestion(recording);
  }

  /**
   * "Anzeigen" (also a record of the statistics): saves an open note first; if
   * that fails, nothing else changes. `stillShown` tells if what asked for it
   * still counts. A flight is shown with the filter "Flüge".
   */
  async open(id: string, stillShown: () => boolean, flight = false): Promise<void> {
    const saved = await this.host.saveNote();
    // A name that could not be saved was reported already.
    if (saved === "refused") return;
    if (saved !== "saved") {
      this.host.showMessage(t("incoming.unsaved"), "error");
      return;
    }
    // Another message or an action of the user came meanwhile.
    if (!stillShown()) return;
    if (!this.tours.knows(id)) {
      this.host.showMessage(t("tours.no_selection"));
      return;
    }
    // The user went back to the name while we waited (a name typed or committed, a rename not done): it must
    // neither be saved half-typed nor be lost to the other tour. No `await` from here to `select()`.
    if (this.tours.nameUnsaved()) return;
    this.host.showTours();
    if (flight) this.tours.revealFlight(id);
    else this.tours.reveal(id);
    await this.tours.select(id);
  }

  // --- questions -------------------------------------------------------------

  /** Reads the questions and shows them; of overlapping reads the newest wins. */
  private async readQuestions(): Promise<void> {
    const read = ++this.reads;
    let questions: TransferQuestion[];
    try {
      questions = await api.transferQuestions();
    } catch (e) {
      if (read === this.reads) {
        this.readFailed = true;
        this.host.showError(e);
      }
      return;
    }
    if (read !== this.reads) return;
    this.readFailed = false;
    this.showQuestions(read, questions);
  }

  /**
   * Updates the list in place: a question that stays keeps its line, its
   * buttons and the focus. One whose answer was stored stays (hidden, and
   * disabled) for a read that began before that, which still lists it; a read
   * after it that lists it again means the answer failed: a new line.
   */
  private showQuestions(read: number, questions: TransferQuestion[]): void {
    const list = $("transfer-questions");
    const wanted = new Set(questions.map((question) => question.upload_id));
    for (const [id, entry] of [...this.entries]) {
      const old = entry.answered !== null && read > entry.answered;
      if (wanted.has(id) && !old) continue;
      entry.item.remove();
      this.entries.delete(id);
    }
    questions.forEach((question, i) => {
      const entry = this.entries.get(question.upload_id) ?? this.add(question);
      if (list.children[i] !== entry.item) list.insertBefore(entry.item, list.children[i] ?? null);
    });
    this.hideIfEmpty();
  }

  private hideIfEmpty(): void {
    $("transfer-questions").hidden = [...this.entries.values()].every((entry) => entry.item.hidden);
  }

  private add(question: TransferQuestion): Entry {
    const text = document.createElement("span");
    text.className = "text";
    const flight = question.item === "flight";
    text.textContent = flight
      ? t("incoming.question.flight_deleted", { date: flightDate(question.start_ms ?? NaN), device: question.device })
      : t(question.kind === "changed" ? "incoming.question.changed" : "incoming.question.deleted", {
          name: question.name ?? this.tours.titleOf(question.tour_id) ?? t("incoming.unnamed"),
          device: question.device,
        });
    const buttons = [true, false].map((yes) => {
      const button = document.createElement("button");
      button.type = "button";
      button.dataset.answer = yes ? "yes" : "no";
      button.textContent = t(yes ? (flight ? "incoming.recreate" : "incoming.yes") : "incoming.no");
      button.addEventListener("click", () => void this.answer(question.upload_id, yes));
      return button;
    });
    const row = document.createElement("div");
    row.className = "row";
    row.append(...buttons);
    const item = document.createElement("li");
    item.dataset.id = question.upload_id;
    item.append(text, row);
    const entry: Entry = { item, buttons, busy: false, answered: null };
    this.entries.set(question.upload_id, entry);
    return entry;
  }

  private setBusy(entry: Entry, busy: boolean): void {
    entry.busy = busy;
    for (const button of entry.buttons) button.disabled = busy;
  }

  /** Sends an answer. Until it is stored, nothing else can be answered for this question. */
  private async answer(id: string, yes: boolean): Promise<void> {
    const entry = this.entries.get(id);
    if (!entry || entry.busy) return;
    this.setBusy(entry, true);
    try {
      await api.transferAnswer(id, yes);
    } catch (e) {
      this.host.showError(e);
      // The question may be gone or replaced: the reading shows what is left.
      await this.readQuestions();
      if (this.entries.get(id) === entry) this.setBusy(entry, false);
      return;
    }
    // Stored: "yes" is carried out now. If that fails, the question comes back as a new line.
    entry.answered = this.reads;
    entry.item.hidden = true;
    this.hideIfEmpty();
    void this.readQuestions();
  }
}
