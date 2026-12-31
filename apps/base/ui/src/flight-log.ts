/**
 * The flight log: the questions whether two recordings are one flight (above
 * the list in "Touren"), the flights before the log (below the total), adding
 * a flight without a track, and the fields and recordings of the open flight.
 * Nothing that is loaded again takes the focus, nor what is being typed.
 */
import {
  api,
  isCommandError,
  type FlightChange,
  type FlightEntry,
  type FlightQuestion,
  type HandTime,
  type Launch,
  type RecordingInfo,
  type ToursOverview,
  type TrackDetail,
} from "./api";
import { FlightEdits } from "./flight-edits";
import { hours, localInstant, localTime, parseHours } from "./format";
import { t, type MessageKey } from "./i18n";
import type { ListForm } from "./list-forms";
import type { FlushResult } from "./notes";
import { isDay, isFlight, isUsable, localDay } from "./tour-filter";
import { clock, day, type ToursPanel } from "./tours";

/** What the flight log needs from the page around it. */
export interface FlightLogHost {
  showMessage(text: string, kind?: "info" | "error"): void;
  /** A notice that came by itself, e.g. when a field is left: it must not take away a message's button. */
  showNotice(text: string): void;
  /** Clears the message line; a message with a button stays. */
  clearMessage(): void;
  showError(e: unknown): void;
  /** Logs an error and returns its text for the user. */
  describeError(e: unknown): string;
}

const $ = <T extends HTMLElement>(id: string): T => document.getElementById(id) as T;

/** A question on the page. */
interface Entry {
  item: HTMLLIElement;
  text: HTMLSpanElement;
  buttons: HTMLButtonElement[];
}

/**
 * How long no question takes an answer after one was given or the questions
 * changed: longer than a double click (400 ms in GTK), whose second click
 * could meet another question than the pilot saw.
 */
const PAUSE_MS = 700;

/** A click comes at once after the event that makes it; one that comes later has no press. */
const CLICK_MS = 50;

/** What has buttons that take no click during a pause. */
const PAUSED = ["flight-questions", "flight-unconfirmed", "flight-hand", "flight-recordings"];

/** The controls that can be unfinished, and their names. Each has a button to go back to its stored value. */
const RESTORABLE = [
  ["flight-date", "flights.date"],
  ["flight-start-at", "flights.start_at"],
] as const;

/** A question about another flight is another question. */
const keyOf = (question: FlightQuestion) => `${question.recording} ${question.flight}`;

type Field = FlightChange["field"];
type Control = HTMLInputElement | HTMLSelectElement;

/** What is wrong with what was entered, and where. */
interface Wrong {
  control: Control;
  message: MessageKey;
}

/** The controls of one field, saved together. */
interface Group {
  field: Field;
  controls: Control[];
  /** What the controls show for a value; nothing for `null`. */
  texts(value: FlightChange | null): string[];
  /** What the controls say. Whatever still shows the value before is as exact as that. */
  read(before: FlightChange | null): FlightChange | Wrong;
  /** Whether the user typed what is there (the `input` event, never a comparison) and it is not handed on. */
  typed: boolean;
  wrong: Wrong | null;
  /**
   * Controls whose date or time was unfinished when another flight was opened.
   * Such a text cannot be read, so they are empty, which is no value: only a
   * new one or going back to the stored ones ends that.
   */
  unfinished: Set<Control>;
}

/** What was entered wrong in a flight that is not open, per control; `null`: unfinished. */
type Draft = (string | null)[];

/** The times typed for a recording and not set yet; `null`: unfinished, see `Group.unfinished`. */
interface TypedTimes {
  flight: string;
  recording: string;
  texts: Draft;
}

/** A recording on the page. */
interface Row {
  item: HTMLLIElement;
  radio: HTMLInputElement;
  name: HTMLSpanElement;
  meta: HTMLSpanElement;
  detach: HTMLButtonElement;
}

const MAX_MINUTES = 24 * 60;

/** Whether a date or time is typed in part only. It has no value then, and its text cannot be read. */
const isHalf = (control: Control) => control.validity.badInput;
/** A time field may leave out that there are no seconds. */
const withSeconds = (time: string) => (time.length === 5 ? `${time}:00` : time);
const isWrong = (read: object): read is Wrong => "control" in read;
const sameTexts = (a: string[], b: string[]) => a.every((text, i) => text === b[i]);

/** Puts a text into a control; a half-typed date or time, which counts as empty, goes as well. */
function put(control: Control, text: string): void {
  if (control.validity.badInput) control.value = control.type === "date" ? "2000-01-01" : "00:00";
  if (control.value !== text) control.value = text;
}

function mark(controls: Control[], wrong: Wrong | null, unfinished?: Set<Control>): void {
  for (const control of controls) {
    control.setAttribute("aria-invalid", String(control === wrong?.control || unfinished?.has(control) === true));
  }
}

function textGroup(field: "pilot" | "glider" | "takeoff_site" | "landing_site", id: string): Group {
  const control = $<HTMLInputElement>(id);
  return {
    field,
    controls: [control],
    texts: (value) => [value?.field === field ? (value.value ?? "") : ""],
    read: () => ({ field, value: control.value.trim() }),
    typed: false,
    wrong: null,
    unfinished: new Set(),
  };
}

function launchGroup(): Group {
  const [kind, text] = [$<HTMLSelectElement>("flight-launch"), $<HTMLInputElement>("flight-launch-text")];
  const change = (value: Launch | null): FlightChange => ({ field: "launch", value });
  return {
    field: "launch",
    controls: [kind, text],
    texts: (value) => {
      const launch = value?.field === "launch" ? value.value : null;
      return [launch?.kind ?? "", launch?.kind === "other" ? launch.text : ""];
    },
    read: () => {
      if (kind.value === "hill" || kind.value === "winch") return change({ kind: kind.value });
      if (kind.value === "") return change(null);
      const other = text.value.trim();
      return other === "" ? { control: text, message: "flights.launch_invalid" } : change({ kind: "other", text: other });
    },
    typed: false,
    wrong: null,
    unfinished: new Set(),
  };
}

function handTexts(hand: HandTime | null): [string, string, string] {
  if (!hand) return ["", "", ""];
  const duration = hand.duration_s === null ? "" : hours(hand.duration_s).replace(" h", "");
  const { start_ms } = hand;
  return isUsable(start_ms) ? [localDay(start_ms), localTime(start_ms, false), duration] : [hand.date, "", duration];
}

/** A flight by hand; without a time of day, its date never becomes a point in time. */
function readHand(
  [date, start, duration]: [HTMLInputElement, HTMLInputElement, HTMLInputElement],
  before: HandTime | null,
): HandTime | Wrong {
  const [oldDate, oldStart, oldDuration] = handTexts(before);
  if (date.validity.badInput || !isDay(date.value)) return { control: date, message: "flights.date_invalid" };
  let time = { date: date.value, start_ms: localInstant(date.value, start.value) };
  if (before && !start.validity.badInput && date.value === oldDate && start.value === oldStart) {
    time = { date: before.date, start_ms: before.start_ms };
  } else if (start.validity.badInput || (start.value !== "" && time.start_ms === null)) {
    return { control: start, message: "flights.time_invalid" };
  }
  if (before && duration.value === oldDuration) return { ...time, duration_s: before.duration_s };
  if (duration.value.trim() === "") return { ...time, duration_s: null };
  const minutes = parseHours(duration.value);
  if (minutes === null || minutes === 0 || minutes > MAX_MINUTES) {
    return { control: duration, message: "flights.duration_invalid" };
  }
  return { ...time, duration_s: minutes * 60 };
}

function handGroup(): Group {
  const controls = (["flight-date", "flight-start-at", "flight-duration"] as const).map((id) =>
    $<HTMLInputElement>(id),
  ) as [HTMLInputElement, HTMLInputElement, HTMLInputElement];
  const handOf = (value: FlightChange | null) => (value?.field === "hand" ? value.value : null);
  return {
    field: "hand",
    controls,
    texts: (value) => handTexts(handOf(value)),
    read: (before) => {
      const hand = readHand(controls, handOf(before));
      return isWrong(hand) ? hand : { field: "hand", value: hand };
    },
    typed: false,
    wrong: null,
    unfinished: new Set(),
  };
}

/**
 * Takeoff and landing of a recording from local times of day with seconds;
 * `null` for one that is incomplete or does not exist. One that still shows
 * the time before is exactly that. The takeoff is on the day that puts it into
 * the recording, the landing on the next day if its time of day is earlier.
 */
export function correctedTimes(
  { start_ms, end_ms, first_ms, last_ms }: RecordingInfo,
  start: string,
  end: string,
): [number | null, number | null] {
  const [from, to] = [withSeconds(start), withSeconds(end)];
  let takeoff: number | null = start_ms;
  if (from !== localTime(start_ms, true)) {
    const days = [start_ms, first_ms, last_ms].map((ms) => localInstant(localDay(ms), from));
    takeoff = days.find((ms) => ms !== null && first_ms <= ms && ms <= last_ms) ?? days[0] ?? null;
  }
  if (to === localTime(end_ms, true)) return [takeoff, end_ms];
  const begin = takeoff ?? start_ms;
  const date = new Date(begin);
  // At noon, as a day can be longer or shorter than 24 hours.
  if (to < localTime(begin, true)) date.setHours(36, 0, 0);
  return [takeoff, localInstant(localDay(date.getTime()), to)];
}

export class FlightLog {
  private readonly entries = new Map<string, Entry>();
  /** Whether an answer is being stored. */
  private answering = false;
  /** Only what was pressed since then counts; nothing does during a pause. */
  private openSince = 0;
  private pauseTimer: number | undefined;
  /**
   * Since when each mouse button and key is down. Repeats of a key are no new
   * presses. Alone, this decides nothing, as a press need not become a click.
   */
  private readonly down = new Map<string, number>();
  /** When the press began whose click should come right now. */
  private clicking: number | null = null;
  private clickingTimer: number | undefined;
  /** When the press of the click being handled began; without a press, the time of the click. */
  private clickBegan = 0;
  /** Until then, the second click of a double click is ignored, as what was clicked is gone. */
  private goneUntil = 0;

  /** The questions on the page. */
  private questions: FlightQuestion[] = [];
  /** The open flight. */
  private open: TrackDetail | null = null;
  private readonly groups: Group[] = [
    textGroup("pilot", "flight-pilot"),
    textGroup("glider", "flight-glider"),
    launchGroup(),
    textGroup("takeoff_site", "flight-takeoff-site"),
    textGroup("landing_site", "flight-landing-site"),
    handGroup(),
  ];
  private readonly edits = new FlightEdits(
    (id, change) => this.store(id, change),
    (id) => void this.tours.flightChanged(id).catch((e) => this.host.showError(e)),
  );
  /** What was entered wrong in flights that are not open, per flight and field. */
  private readonly drafts = new Map<string, Map<Field, Draft>>();
  /** The last wrong entry of each field, which counts once however often it is read. */
  private readonly lastWrong = new Map<string, string>();
  private wrongEdits = 0;
  /** What runs on each flight; it never fails. */
  private readonly actions = new Map<string, Promise<void>>();
  private readonly rows = new Map<string, Row>();
  /** The flight and recording whose times are in the time fields. */
  private timesOf: { flight: string; recording: string } | null = null;
  /** Per flight and recording: in another flight, a recording is another matter. */
  private readonly typedTimes = new Map<string, TypedTimes>();
  private timeEdits = 0;
  /** The flight that can be confirmed on the page. */
  private confirmable: string | null = null;
  /** Whether the user typed something in the form of a new flight. */
  private newTyped = false;
  private readonly newForm: ListForm = {
    main: $("flight-new-save"),
    opener: $("flight-add"),
    busy: () => ($<HTMLButtonElement>("flight-new-save").disabled ? t("flights.new.running") : null),
    giveWay: () => {
      if (!this.newTyped) this.closeNew();
    },
  };

  constructor(
    private readonly tours: ToursPanel,
    private readonly host: FlightLogHost,
  ) {
    tours.onOverview((overview) => {
      this.showQuestions(overview);
      this.render();
    });
    tours.onSelect((detail) => this.update(detail));
    tours.onDelete({ before: (id) => this.beforeDelete(id), after: (id) => this.drop(id) });
    this.watchPresses();
    this.watchFields();
    this.watchRecordings();
    this.watchNew();
    $<HTMLInputElement>("flight-start-time").placeholder = t("flights.start.time_hint");
    $("flight-start-edit").addEventListener("click", () => this.toggleStart($("flight-start").hidden === true));
    $("flight-start").addEventListener("submit", (e) => {
      e.preventDefault();
      void this.saveStart();
    });
  }

  // --- questions -------------------------------------------------------------

  /**
   * Updates the list in place: a question that stays keeps its line, its
   * buttons and the focus. Lists read before an answer was stored never come
   * here, see `ToursPanel.answered`.
   */
  private showQuestions({ questions }: ToursOverview): void {
    const list = $("flight-questions");
    const shown = questions.filter((question) => this.tours.knows(question.flight));
    this.questions = shown;
    const wanted = new Set(shown.map(keyOf));
    let changed = false;
    for (const [key, entry] of [...this.entries]) {
      if (wanted.has(key)) continue;
      this.remove(key, entry);
      changed = true;
    }
    shown.forEach((question, i) => {
      const entry = this.entries.get(keyOf(question)) ?? this.add(question);
      const text = t("flights.question", {
        label: question.label,
        date: day(question.start_ms),
        start: clock(question.start_ms),
        end: clock(question.end_ms),
        name: this.tours.titleOf(question.flight) ?? "",
      });
      if (entry.text.textContent !== text) {
        entry.text.textContent = text;
        changed = true;
      }
      if (list.children[i] !== entry.item) {
        list.insertBefore(entry.item, list.children[i] ?? null);
        changed = true;
      }
    });
    if (changed) this.pause();
    list.hidden = this.entries.size === 0;
  }

  private add(question: FlightQuestion): Entry {
    const text = document.createElement("span");
    text.className = "text";
    const buttons = [true, false].map((same) => {
      const button = document.createElement("button");
      button.type = "button";
      button.textContent = t(same ? "flights.question.yes" : "flights.question.no");
      button.addEventListener("click", () => {
        if (this.takesClick()) void this.answer(question, same);
      });
      return button;
    });
    const row = document.createElement("div");
    row.className = "row";
    row.append(...buttons);
    const item = document.createElement("li");
    item.dataset.recording = question.recording;
    item.append(text, row);
    const entry = { item, text, buttons };
    this.entries.set(keyOf(question), entry);
    return entry;
  }

  /**
   * Scrolls the question about this recording into view, without the focus.
   * `false` if there is none (any more).
   */
  revealQuestion(recording: string): boolean {
    const entry = [...this.entries.values()].find(({ item }) => item.dataset.recording === recording);
    entry?.item.scrollIntoView({ block: "nearest" });
    return entry !== undefined;
  }

  private remove(key: string, entry: Entry): void {
    entry.item.remove();
    this.entries.delete(key);
    $("flight-questions").hidden = this.entries.size === 0;
  }

  /**
   * Starts the pause anew. The other buttons are not disabled, as that could
   * take the focus away; they only look like it.
   */
  private pause(): void {
    this.openSince = Infinity;
    for (const id of PAUSED) $(id).setAttribute("aria-busy", "true");
    clearTimeout(this.pauseTimer);
    this.pauseTimer = window.setTimeout(() => {
      // Its end starts another pause.
      if (this.answering) return;
      this.openSince = performance.now();
      for (const id of PAUSED) $(id).removeAttribute("aria-busy");
    }, PAUSE_MS);
  }

  /** What was clicked is gone: the second click of a double click must not meet what comes in its place. */
  private clickedAway(): void {
    this.goneUntil = performance.now() + PAUSE_MS;
    this.pause();
  }

  /**
   * Notes when the press of each click began. A press is joined with a click
   * only by the event that makes the click: letting go of the mouse or Space,
   * or pressing Enter. A click without one, e.g. from a screen reader, has no
   * press. Where it was pressed does not matter, as questions can move.
   */
  private watchPresses(): void {
    const capture = { capture: true };
    const mouse = ({ button }: MouseEvent) => `mouse ${button}`;
    window.addEventListener("mousedown", (e) => this.down.set(mouse(e), performance.now()), capture);
    window.addEventListener("mouseup", (e) => this.expectClick(mouse(e), true), capture);
    window.addEventListener(
      "keydown",
      ({ key, repeat }) => {
        if (key !== "Enter" && key !== " ") return;
        if (!this.down.has(key)) this.down.set(key, repeat ? 0 : performance.now());
        if (key === "Enter") this.expectClick(key, false);
      },
      capture,
    );
    window.addEventListener(
      "keyup",
      ({ key }) => {
        if (key === " ") this.expectClick(key, true);
        else this.down.delete(key);
      },
      capture,
    );
    window.addEventListener("blur", () => {
      for (const key of ["Enter", " "]) this.down.delete(key);
    });
    window.addEventListener(
      "click",
      (e) => {
        this.clickBegan = this.clicking ?? performance.now();
        this.clicking = null;
        if (e.detail < 2 || performance.now() > this.goneUntil) return;
        e.preventDefault();
        e.stopPropagation();
      },
      capture,
    );
  }

  /** The click of this press comes now, if at all. A press whose begin was missed counts as old. */
  private expectClick(input: string, ended: boolean): void {
    this.clicking = this.down.get(input) ?? 0;
    if (ended) this.down.delete(input);
    clearTimeout(this.clickingTimer);
    this.clickingTimer = window.setTimeout(() => (this.clicking = null), CLICK_MS);
  }

  /** Whether a click counts: if its press, not only its end, came after the pause. */
  private takesClick(): boolean {
    return this.clickBegan >= this.openSince;
  }

  /** Sends an answer. Until it has come to something, and in the pause after it, no question can be answered. */
  private async answer(question: FlightQuestion, same: boolean): Promise<void> {
    const key = keyOf(question);
    const entry = this.entries.get(key);
    if (!entry || entry.buttons.some((button) => button.disabled)) return;
    // The open flight may be the one that has the recording until now.
    const own = this.open?.flight?.recordings.some(({ id }) => id === question.recording);
    const flights = own && this.open ? [question.flight, this.open.record.id] : [question.flight];
    if (flights.some((id) => this.tours.isDeleting(id))) return;
    const lock = (locked: boolean) => {
      for (const button of entry.buttons) button.disabled = locked;
    };
    lock(true);
    this.answering = true;
    this.pause();
    this.host.showMessage("");
    this.commit();
    const unconfirmed = this.tours.unconfirmed();
    const running = flights.flatMap((id) => this.actions.get(id) ?? []);
    const send = () => api.flightAnswer(question.recording, question.flight, same);
    const answer = running.length > 0 ? Promise.all(running).then(send) : send();
    this.begin(flights, answer);
    let flight: string;
    try {
      flight = await answer;
    } catch (e) {
      if (isCommandError(e) && e.code === "flight_question_changed") {
        this.host.showMessage(t("error.flight_question_changed"), "error");
      } else {
        this.host.showError(e);
      }
      // Shows the question as it is now. If that fails, it is only logged: the first error stays.
      await this.tours.refresh().catch((again) => this.host.describeError(again));
      lock(false);
      this.answering = false;
      this.pause();
      return;
    }
    // Stored: if a list read from now on has it, it is asked anew.
    if (this.entries.get(key) === entry) this.remove(key, entry);
    this.answering = false;
    this.pause();
    await this.tours.answered(flight, unconfirmed).catch((e) => this.host.showError(e));
  }

  // --- flights before the log ------------------------------------------------

  private toggleStart(open: boolean): void {
    $("flight-start").hidden = !open;
    $("flight-start-edit").setAttribute("aria-expanded", String(open));
    if (!open) return;
    const { flights, minutes } = this.tours.startValue();
    const [count, time] = this.startFields();
    count.value = String(flights);
    time.value = minutes === null ? "" : hours(minutes * 60).replace(" h", "");
    for (const field of [count, time]) field.removeAttribute("aria-invalid");
  }

  private startFields(): [HTMLInputElement, HTMLInputElement] {
    return [$("flight-start-count"), $("flight-start-time")];
  }

  /** Saves the two fields. Whatever is wrong, they stay as they are. */
  private async saveStart(): Promise<void> {
    const button = $<HTMLButtonElement>("flight-start-save");
    if (button.disabled) return;
    this.host.showMessage("");
    const [count, time] = this.startFields();
    const flights = /^\d{1,6}$/.test(count.value.trim()) ? Number(count.value) : null;
    const minutes = parseHours(time.value);
    const checks: [HTMLInputElement, boolean, MessageKey][] = [
      [count, flights !== null, "flights.start.count_invalid"],
      [time, minutes !== null || time.value.trim() === "", "flights.start.time_invalid"],
    ];
    for (const [field, valid] of checks) field.setAttribute("aria-invalid", String(!valid));
    const wrong = checks.find(([, valid]) => !valid);
    if (wrong || flights === null) {
      if (wrong) this.host.showMessage(t(wrong[2]), "error");
      return;
    }
    const controls = [button, count, time, $<HTMLButtonElement>("flight-start-edit")];
    for (const control of controls) control.disabled = true;
    const value = { flights, minutes };
    try {
      await api.flightSetStartValue(value);
      this.toggleStart(false);
    } catch (e) {
      this.host.showError(e);
      return;
    } finally {
      for (const control of controls) control.disabled = false;
    }
    await this.tours.startValueStored(value).catch((e) => this.host.showError(e));
  }

  // --- a new flight ----------------------------------------------------------

  private watchNew(): void {
    $("flight-new-duration").setAttribute("placeholder", t("flights.duration_hint"));
    for (const field of this.newFields()) {
      field.addEventListener("input", () => {
        this.newTyped = true;
        mark([field], null);
      });
    }
    this.tours.forms.add(this.newForm);
    $("flight-add").addEventListener("click", () => this.openNew());
    $("flight-new-cancel").addEventListener("click", () => this.closeNew());
    $("flight-new").addEventListener("submit", (e) => {
      e.preventDefault();
      void this.addFlight();
    });
  }

  private newFields(): [HTMLInputElement, HTMLInputElement, HTMLInputElement] {
    return [$("flight-new-date"), $("flight-new-start"), $("flight-new-duration")];
  }

  /** What was typed stays if it is open already. */
  private openNew(): void {
    if (this.tours.forms.blocked(this.newForm) !== null) return;
    const fields = this.newFields();
    if ($("flight-new").hidden) {
      [localDay(Date.now()), "", ""].forEach((text, i) => put(fields[i]!, text));
      mark(fields, null);
      $("flight-new").hidden = false;
      this.newTyped = false;
      this.pause();
    }
    this.tours.forms.opened(this.newForm);
    fields[0].focus();
  }

  private closeNew(): void {
    $("flight-new").hidden = true;
    this.tours.forms.closed(this.newForm);
    this.clickedAway();
  }

  /** Adds a flight without a track. Whatever goes wrong, the fields stay as they are. */
  private async addFlight(): Promise<void> {
    const fields = this.newFields();
    const controls = [...fields, $<HTMLButtonElement>("flight-new-save"), $<HTMLButtonElement>("flight-new-cancel")];
    if ($("flight-new").hidden || controls.some((control) => control.disabled)) return;
    this.host.showMessage("");
    let hand = readHand(fields, null);
    // Both are YYYY-MM-DD.
    if (!isWrong(hand) && hand.date > localDay(Date.now())) {
      hand = { control: fields[0], message: "flights.date_future" };
    }
    mark(fields, isWrong(hand) ? hand : null);
    if (isWrong(hand)) {
      this.host.showMessage(t(hand.message), "error");
      return;
    }
    const lock = (locked: boolean) => {
      for (const control of controls) control.disabled = locked;
      this.tours.forms.show();
    };
    lock(true);
    let id: string;
    try {
      id = await api.flightAdd(hand);
    } catch (e) {
      this.host.showError(e);
      return;
    } finally {
      lock(false);
    }
    this.closeNew();
    await this.tours.flightAdded(id).catch((e) => this.host.showError(e));
  }

  // --- the open flight -------------------------------------------------------

  /** Leaving the "Touren" section saves what was typed. */
  setActive(active: boolean): void {
    if (!active) this.save(false);
  }

  /** The selected tour or what is known of it changed. */
  private update(detail: TrackDetail | null): void {
    const open = detail && isFlight(detail.record) ? detail : null;
    const switched = open?.record.id !== this.open?.record.id;
    // Belongs to the flight open until now, so it comes before the switch.
    if (switched) this.leave();
    this.open = open;
    if (switched) this.enter();
    this.render();
  }

  /** Saves what was typed, and keeps what is wrong until the flight is open again. */
  private leave(): void {
    if (!this.open) return;
    const { id } = this.open.record;
    const focused = document.activeElement;
    // Letters typed from now on must not go to the next flight.
    if (focused instanceof HTMLElement && $("tab-logbook").contains(focused)) focused.blur();
    this.save(true);
    this.noteTimes();
    const name = this.tours.titleOf(id);
    if (name === null) return;
    const drafts = new Map<Field, Draft>();
    for (const group of this.groups) {
      if (!group.wrong) continue;
      const draft = group.controls.map((control) => (this.isUnfinished(group, control) ? null : control.value));
      drafts.set(group.field, draft);
      if (draft.includes(null)) this.tours.notice(t("flights.incomplete", { name }));
      else this.host.showNotice(t(group.wrong.message));
    }
    if (drafts.size > 0) this.drafts.set(id, drafts);
  }

  private enter(): void {
    const id = this.open?.record.id;
    const drafts = id === undefined ? undefined : this.drafts.get(id);
    if (id !== undefined) this.drafts.delete(id);
    for (const group of this.groups) {
      const before = this.valueOf(group.field);
      const draft = drafts?.get(group.field);
      (draft ?? group.texts(before)).forEach((text, i) => put(group.controls[i]!, text ?? ""));
      group.unfinished = new Set(group.controls.filter((_, i) => draft?.[i] === null));
      group.typed = draft !== undefined;
      group.wrong = draft ? this.wrongIn(group, before) : null;
      mark(group.controls, group.wrong, group.unfinished);
    }
  }

  /** Forgets everything about a flight that is gone, also what was typed meanwhile. */
  private drop(id: string): void {
    this.edits.forget(id);
    this.drafts.delete(id);
    for (const [key, { flight }] of [...this.typedTimes]) if (flight === id) this.typedTimes.delete(key);
    if (this.timesOf?.flight === id) this.timesOf = null;
    if (this.open?.record.id !== id) return;
    this.open = null;
    this.enter();
    this.render();
  }

  /** The open flight in the newest list. How it was when it was loaded does not matter. */
  private entry(): FlightEntry | null {
    return this.open ? (this.tours.item(this.open.record.id)?.flight ?? null) : null;
  }

  /** Whether what only flights have can be changed. */
  private isEditable(): boolean {
    return this.open?.flight != null && this.entry()?.confirmed === true;
  }

  private render(): void {
    this.renderUnconfirmed();
    this.renderFields();
    this.renderRecordings();
  }

  // --- fields ----------------------------------------------------------------

  private watchFields(): void {
    const launch = $<HTMLSelectElement>("flight-launch");
    const launchText = $<HTMLInputElement>("flight-launch-text");
    const kinds = ["hill", "winch", "other"] as const;
    launch.replaceChildren(new Option("", ""), ...kinds.map((kind) => new Option(t(`flights.launch.${kind}`), kind)));
    launchText.setAttribute("aria-label", t("flights.launch.text"));
    $("flight-duration").setAttribute("placeholder", t("flights.duration_hint"));
    for (const group of this.groups) {
      for (const control of group.controls) {
        control.addEventListener("input", () => {
          group.typed = true;
          group.wrong = null;
          if (control.value !== "") group.unfinished.delete(control);
          // Each one is another, but cannot be told from the one before.
          if (isHalf(control) && this.open) this.lastWrong.set(`${this.open.record.id} ${group.field}`, "");
          mark(group.controls, null, group.unfinished);
          if (group.field === "launch") this.renderLaunchText();
          if (group.field === "hand") this.renderHand();
        });
        // Not for dates and times: while one is typed, each digit is a change.
        if (control.type === "text") control.addEventListener("change", () => this.saveGroup(group, true));
        control.addEventListener("focusout", (e: Event) => {
          const next = (e as FocusEvent).relatedTarget as Control | null;
          if (group.field !== "launch" || !next || !group.controls.includes(next)) this.saveGroup(group, true);
        });
      }
      if (group.field !== "launch") continue;
      launch.addEventListener("change", () => {
        // Its text comes next.
        if (launch.value === "other" && launchText.value.trim() === "") launchText.focus();
        else this.saveGroup(group, true);
      });
    }
    for (const [id, name] of RESTORABLE) {
      const button = $(`${id}-restore`);
      button.setAttribute("aria-label", t("flights.restore.label", { field: t(name) }));
      button.addEventListener("click", () => {
        if (this.takesClick()) this.restore($<HTMLInputElement>(id));
      });
    }
    document.querySelector("#track-detail .tabs")!.addEventListener("click", () => this.save(true));
  }

  /** The newest value of a field of the open flight, also if it is not saved yet. */
  private valueOf(field: Field): FlightChange | null {
    if (!this.open) return null;
    const pending = this.edits.pending(this.open.record.id, field);
    const flight = this.open.flight;
    if (pending || !flight) return pending ?? null;
    if (field === "hand") return flight.hand && { field, value: flight.hand };
    return field === "launch"
      ? { field, value: flight.fields.launch }
      : { field, value: flight.fields[field] ?? "" };
  }

  private isTyped(group: Group): boolean {
    // Half a date or time may come without an event.
    return group.typed || group.controls.some(isHalf);
  }

  /** Whether the date or time is, or was before the switch, typed in part only. */
  private isUnfinished(group: Group, control: Control): boolean {
    return isHalf(control) || group.unfinished.has(control);
  }

  /** What is wrong in a group. While a control is unfinished, nothing of the group is sent: they are one value. */
  private wrongIn(group: Group, before: FlightChange | null): Wrong | null {
    const [control] = group.unfinished;
    const read = group.read(before);
    if (isWrong(read) && !group.unfinished.has(read.control)) return read;
    if (!control) return isWrong(read) ? read : null;
    const date = control instanceof HTMLInputElement && control.type === "date";
    return { control, message: date ? "flights.date_invalid" : "flights.time_invalid" };
  }

  /**
   * Goes back to the stored value of one unfinished control. Other marks and
   * what was typed beside it stay; without a mark, the group is saved.
   */
  private restore(control: Control): void {
    const group = this.groups.find(({ unfinished }) => unfinished.has(control));
    if (!group) return;
    put(control, group.texts(this.valueOf(group.field))[group.controls.indexOf(control)]!);
    group.unfinished.delete(control);
    this.saveGroup(group, true);
    this.renderFields();
    this.clickedAway();
  }

  /** Hands what was typed to the saves. What is wrong stays, marked. */
  commit(): void {
    this.save(false);
  }

  /** `notify`: says what is wrong. */
  private save(notify: boolean): void {
    for (const group of this.groups) this.saveGroup(group, notify);
  }

  private saveGroup(group: Group, notify: boolean): void {
    if (!this.open || !this.isTyped(group)) return;
    const { id } = this.open.record;
    const key = `${id} ${group.field}`;
    const before = this.valueOf(group.field);
    const read = group.read(before);
    const wrong = this.wrongIn(group, before);
    if (wrong || isWrong(read)) {
      const texts = JSON.stringify(
        group.controls.map((control) => (this.isUnfinished(group, control) ? null : control.value)),
      );
      if (texts !== this.lastWrong.get(key)) this.wrongEdits += 1;
      this.lastWrong.set(key, texts);
      group.typed = true;
      group.wrong = wrong;
      mark(group.controls, wrong, group.unfinished);
      if (notify && wrong) this.host.showNotice(t(wrong.message));
      return;
    }
    // What it said about a wrong entry is over.
    if (this.lastWrong.delete(key)) this.host.clearMessage();
    group.typed = false;
    group.wrong = null;
    mark(group.controls, null);
    // Also again if it waits or has failed, see `FlightEdits.set`.
    const pending = this.edits.pending(id, group.field);
    if (pending || !sameTexts(group.texts(read), group.texts(before))) this.edits.set(id, read);
  }

  private async store(id: string, change: FlightChange): Promise<void> {
    /** Not if a newer value replaced it, or the flight was deleted. */
    const wanted = () => this.edits.pending(id, change.field) === change;
    try {
      await api.flightChange(id, change);
    } catch (e) {
      if (isCommandError(e) && e.code === "not_found") {
        // Gone, e.g. joined with another flight: nothing is left to save.
        if (wanted()) this.vanished(id);
        return;
      }
      if (wanted()) this.host.showError(e);
      throw e;
    }
    if (this.edits.pending(id, change.field)) this.tours.flightStored(id, change);
  }

  /** The core does not have the flight any more. */
  private vanished(id: string): void {
    this.drop(id);
    void this.tours.flightChanged(id).catch((e) => this.host.showError(e));
  }

  /**
   * Saves what was typed and everything that is not saved yet, or that failed,
   * before the window closes or another tour is shown. Waits at most
   * `timeoutMs`. Wrong entries count as failed, unless their flight is gone.
   * For times that are not set see `unappliedTimes`.
   */
  async flush(timeoutMs: number): Promise<FlushResult> {
    this.commit();
    const result = await this.edits.flush(timeoutMs);
    for (const id of [...this.drafts.keys()]) if (!this.tours.knows(id)) this.drafts.delete(id);
    const wrong = this.open && this.tours.knows(this.open.record.id) && this.groups.some((group) => group.wrong);
    return wrong || this.drafts.size > 0 ? "failed" : result;
  }

  /** Counts what the user entered, also if it was wrong, but not further tries to save it. */
  newEdits(): number {
    return this.edits.newEdits() + this.wrongEdits + this.timeEdits;
  }

  /**
   * The names of the flights with typed times that are not set, for closing.
   * Whether the recordings are still in their flights, only the core knows.
   * What it does not say in `timeoutMs` counts.
   */
  async unappliedTimes(timeoutMs: number): Promise<string[]> {
    this.noteTimes();
    const typed = [...this.typedTimes];
    let timer: ReturnType<typeof setTimeout> | undefined;
    const timeout = new Promise<true>((resolve) => {
      timer = setTimeout(() => resolve(true), timeoutMs);
    });
    const counts = await Promise.all(typed.map(([, times]) => Promise.race([this.isUnapplied(times), timeout])));
    clearTimeout(timer);
    const names = typed.flatMap(([, { flight }], i) => (counts[i] ? (this.tours.titleOf(flight) ?? []) : []));
    return [...new Set(names)];
  }

  /** Asks the core. Times whose flight or recording is gone are dropped. */
  private async isUnapplied(times: TypedTimes): Promise<boolean> {
    try {
      const { flight } = await api.trackDetail(times.flight);
      const recording = flight?.recordings.find(({ id }) => id === times.recording);
      // Damaged flight data says nothing about the recordings.
      if (!flight || recording) return !recording || differs(times, recording);
    } catch (e) {
      if (!isCommandError(e) || e.code !== "not_found") {
        this.host.describeError(e);
        return true;
      }
    }
    const key = timesKey(times);
    if (this.typedTimes.get(key) === times) this.typedTimes.delete(key);
    return false;
  }

  /** Saves everything of one flight, also what failed, and waits for it; `false` if something failed. */
  private async saved(id: string): Promise<boolean> {
    this.save(true);
    const pending = () => this.groups.flatMap(({ field }) => this.edits.pending(id, field) ?? []);
    for (const change of pending()) this.edits.set(id, change);
    await this.edits.settled(id);
    return pending().length === 0;
  }

  /** What was typed stays, also if it is saved by now and the core wrote it differently, e.g. without blanks. */
  private renderFields(): void {
    const editable = this.isEditable();
    for (const group of this.groups) {
      for (const control of group.controls) control.disabled = !editable;
      if (this.isTyped(group)) continue;
      const before = this.valueOf(group.field);
      const texts = group.texts(before);
      if (group.controls.some((control) => control === document.activeElement)) {
        const read = group.read(before);
        if (!isWrong(read) && sameTexts(group.texts(read), texts)) continue;
      }
      group.controls.forEach((control, i) => put(control, texts[i]!));
    }
    this.renderLaunchText();
    this.renderHand();
  }

  private renderHand(): void {
    const hand = this.groups.find(({ field }) => field === "hand");
    for (const [id] of RESTORABLE) {
      const button = $<HTMLButtonElement>(`${id}-restore`);
      button.hidden = !hand?.unfinished.has($<HTMLInputElement>(id));
      button.disabled = !this.isEditable();
    }
    // It stays while something in it is not handed on, e.g. after an answer added a track.
    const byHand = this.open?.flight?.by_hand === true && this.entry()?.has_track === false;
    $("flight-hand").hidden = !byHand && !(hand && this.isTyped(hand));
  }

  private renderLaunchText(): void {
    $("flight-launch-text").hidden = $<HTMLSelectElement>("flight-launch").value !== "other";
  }

  // --- actions ---------------------------------------------------------------

  /** Keeps these flights locked until `run` is over, however it ends. */
  private begin(flights: string[], run: Promise<unknown>): void {
    const focused = document.activeElement;
    const done = run.then(
      () => undefined,
      () => undefined,
    );
    for (const id of flights) this.actions.set(id, done);
    this.render();
    void done.then(() => {
      for (const id of flights) if (this.actions.get(id) === done) this.actions.delete(id);
      this.pause();
      this.render();
      // Locking took it away.
      if (document.activeElement !== document.body || !(focused instanceof HTMLElement)) return;
      if ($("flight-recordings").contains(focused)) focused.focus({ preventScroll: true });
    });
  }

  /**
   * Runs what the user wants of a flight, after everything of it is saved, and
   * only if nothing else runs on it. What could not be saved stays pending and
   * was reported. `ask`: a question first. `sure`: only if all could be saved.
   * Resolves to whether it was done; the user knows why not.
   */
  private async act(
    id: string,
    work: () => Promise<unknown>,
    { ask, sure = false }: { ask?: string; sure?: boolean } = {},
  ): Promise<boolean> {
    if (this.actions.has(id) || this.tours.isDeleting(id)) {
      this.render();
      return false;
    }
    this.host.showMessage("");
    const run = this.runAction(id, work, ask, sure).catch((e) => {
      this.host.showError(e);
      return false;
    });
    this.begin([id], run);
    return run;
  }

  private async runAction(
    id: string,
    work: () => Promise<unknown>,
    ask: string | undefined,
    sure: boolean,
  ): Promise<boolean> {
    if (ask !== undefined && !(await this.tours.confirm(ask))) return false;
    if (!(await this.saved(id)) && sure) {
      this.host.showMessage(t("flights.unsaved"), "error");
      return false;
    }
    try {
      await work();
    } catch (e) {
      if (isCommandError(e) && e.code === "not_found") this.drop(id);
      else this.host.showError(e);
      // Shows it as it is now. If that fails, it is only logged: the first error stays.
      await this.tours.flightChanged(id).catch((again) => this.host.describeError(again));
      return false;
    }
    await this.tours.flightChanged(id);
    return true;
  }

  /** Before a flight is deleted, whatever runs on it and its saves come to an end. */
  private async beforeDelete(id: string): Promise<boolean> {
    await this.actions.get(id);
    if (await this.saved(id)) return true;
    this.host.showMessage(t("flights.unsaved"), "error");
    return false;
  }

  /** Whether a question about a recording of the open flight is on the page. */
  private isAsked(): boolean {
    const recordings = this.open?.flight?.recordings ?? [];
    return recordings.some(({ id }) => this.questions.some((question) => question.recording === id));
  }

  private renderUnconfirmed(): void {
    const id = this.open?.record.id ?? null;
    const unconfirmed = this.entry()?.confirmed === false;
    const asked = this.isAsked();
    const button = $<HTMLButtonElement>("flight-confirm");
    $("flight-unconfirmed").hidden = !unconfirmed;
    $("flight-confirm-question").hidden = !asked;
    button.hidden = asked;
    button.disabled = !this.open?.flight || id === null || this.actions.has(id);
    const confirmable = unconfirmed && !asked ? id : null;
    // It must not take the second click on what was there before.
    if (confirmable !== null && confirmable !== this.confirmable) this.pause();
    this.confirmable = confirmable;
  }

  private async confirm(): Promise<void> {
    const id = this.open?.record.id;
    if (id === undefined || !(await this.act(id, () => api.flightConfirm(id), { sure: true }))) return;
    // It waits for the answer to a question about another recording.
    if (this.open?.record.id !== id || this.entry()?.confirmed !== false || this.isAsked()) return;
    this.host.showMessage(t("flights.confirm.later"));
  }

  // --- recordings ------------------------------------------------------------

  private timeFields(): [HTMLInputElement, HTMLInputElement] {
    return [$("recording-start"), $("recording-end")];
  }

  private watchRecordings(): void {
    const fields = this.timeFields();
    for (const field of fields) {
      field.addEventListener("input", () => {
        this.timeEdits += 1;
        this.keepTimes();
        this.renderUnapplied();
      });
      // Half a time may come without an event.
      field.addEventListener("focusout", () => {
        if (this.noteTimes()) this.renderUnapplied();
      });
    }
    const onClick = (id: string, run: () => Promise<unknown>) => {
      $(id).addEventListener("click", () => {
        if (this.takesClick()) void run();
      });
    };
    onClick("flight-confirm", () => this.confirm());
    onClick("recording-save", () => this.correct());
    onClick("recording-discard", async () => this.discardTimes());
    onClick("recording-detected", () => this.setTimes(null));
  }

  /** The recording the open flight has its track from. */
  private chosen(): RecordingInfo | undefined {
    return this.open?.flight?.recordings.find(({ active }) => active);
  }

  /** The times typed for the recording in the fields. */
  private typedNow(): TypedTimes | undefined {
    return this.timesOf ? this.typedTimes.get(timesKey(this.timesOf)) : undefined;
  }

  /** Keeps what is in the fields, unless it is what is stored. */
  private keepTimes(): void {
    if (!this.timesOf) return;
    const before = this.typedNow();
    const texts = this.timeFields().map((field, i) =>
      // An empty field that was unfinished still is, see `Group.unfinished`.
      isHalf(field) || (field.value === "" && before?.texts[i] === null) ? null : field.value,
    );
    const times = { ...this.timesOf, texts };
    const recording = this.open?.flight?.recordings.find(({ id }) => id === times.recording);
    if (recording && !differs(times, recording)) this.typedTimes.delete(timesKey(times));
    else this.typedTimes.set(timesKey(times), times);
  }

  /** Keeps half a time that came without an event, as a new edit; returns whether there was one. */
  private noteTimes(): boolean {
    const known = this.typedNow()?.texts;
    if (!this.timesOf || !this.timeFields().some((field, i) => isHalf(field) && known?.[i] !== null)) return false;
    this.timeEdits += 1;
    this.keepTimes();
    return true;
  }

  private discardTimes(): void {
    if (this.timesOf) this.typedTimes.delete(timesKey(this.timesOf));
    // Filled as if it were another recording.
    this.timesOf = null;
    this.renderRecordings();
    this.clickedAway();
  }

  /** Says that the times in the fields are not set, and marks unfinished ones. */
  private renderUnapplied(): void {
    const recording = this.chosen();
    const typed = this.typedNow();
    const unapplied = recording !== undefined && typed !== undefined && differs(typed, recording);
    $("recording-unapplied").hidden = !unapplied;
    $("recording-discard").hidden = !unapplied;
    const fields = this.timeFields();
    mark(fields, null, new Set(fields.filter((_, i) => typed?.texts[i] === null)));
  }

  /** Sets the times as they are in the fields. */
  private async correct(): Promise<void> {
    const recording = this.chosen();
    if (!recording) return;
    const fields = this.timeFields();
    const [start, end] = fields.map((field) => (isHalf(field) ? "" : field.value)) as [string, string];
    const [from, to] = correctedTimes(recording, start, end);
    if (from !== null && to !== null) {
      mark(fields, null);
      await this.setTimes([from, to]);
      return;
    }
    const wrong: Wrong = { control: fields[from === null ? 0 : 1], message: "flights.time_invalid" };
    const typed = this.typedNow()?.texts;
    mark(fields, wrong, new Set(fields.filter((_, i) => typed?.[i] === null)));
    this.host.showMessage(t(wrong.message), "error");
  }

  /** Takeoff and landing of the chosen recording; `null` goes back to the detected ones. */
  private async setTimes(times: [number, number] | null): Promise<void> {
    const recording = this.chosen();
    const id = this.open?.record.id;
    if (!recording || id === undefined) return;
    await this.act(id, async () => {
      await api.flightSetTimes(id, recording.id, times);
      // The detected ones are not those that were typed.
      if (times) this.typedTimes.delete(timesKey({ flight: id, recording: recording.id }));
    });
  }

  /** Updates the lines in place, so that they keep the focus and their clicks. */
  private renderRecordings(): void {
    const id = this.open?.record.id ?? null;
    const recordings = this.open?.flight?.recordings ?? [];
    const editable = this.isEditable();
    const busy = id !== null && this.actions.has(id);
    const list = $("recording-list");
    for (const [key, { item }] of [...this.rows]) {
      if (recordings.some((recording) => recording.id === key)) continue;
      item.remove();
      this.rows.delete(key);
    }
    recordings.forEach((recording, i) => {
      const known = this.rows.get(recording.id);
      const row = known ?? this.addRow(recording.id);
      row.name.textContent = recording.label;
      const typed = id === null ? undefined : this.typedTimes.get(timesKey({ flight: id, recording: recording.id }));
      const unapplied = typed && differs(typed, recording) ? ` · ${t("flights.times.unapplied_short")}` : "";
      row.meta.textContent = `${clock(recording.start_ms)}–${clock(recording.end_ms)}${unapplied}`;
      // Until it is done, the one that was clicked is marked.
      if (!known || !busy) row.radio.checked = recording.active;
      row.radio.disabled = !editable || busy;
      row.detach.disabled = busy;
      // The last one can only leave a flight that was entered by hand.
      row.detach.hidden = !editable || !(recordings.length > 1 || this.open?.flight?.by_hand);
      if (list.children[i] !== row.item) list.insertBefore(row.item, list.children[i] ?? null);
    });
    $("flight-recordings").hidden = recordings.length === 0;
    this.renderTimes(editable, busy);
  }

  private renderTimes(editable: boolean, busy: boolean): void {
    const recording = this.chosen();
    const fields = this.timeFields();
    for (const control of [...fields, $<HTMLButtonElement>("recording-save"), $<HTMLButtonElement>("recording-detected")]) {
      control.disabled = !recording || !editable || busy;
    }
    $("recording-detected").hidden = !recording?.corrected;
    $("recording-hint").textContent = recording ? hintOf(recording) : "";
    const flight = this.open?.record.id;
    const next = recording && flight !== undefined ? { flight, recording: recording.id } : null;
    const other = (next && timesKey(next)) !== (this.timesOf && timesKey(this.timesOf));
    if (other) {
      this.noteTimes();
      this.timesOf = next;
      this.renderUnapplied();
    }
    if (!recording) return;
    const typed = this.typedNow()?.texts;
    const times = [recording.start_ms, recording.end_ms].map((ms) => localTime(ms, true));
    // What was typed stays until the new times are there.
    if (other || !(typed || busy || fields.some(isHalf))) {
      (typed ?? times).forEach((text, i) => put(fields[i]!, text ?? ""));
    }
    const unset = typed !== undefined && differs({ texts: typed }, recording);
    $("recording-unapplied").hidden = !unset;
    const discard = $<HTMLButtonElement>("recording-discard");
    discard.hidden = !unset;
    discard.disabled = busy;
  }

  private addRow(recording: string): Row {
    const radio = document.createElement("input");
    radio.type = "radio";
    radio.name = "flight-recording";
    const name = document.createElement("span");
    name.className = "name";
    const meta = document.createElement("span");
    meta.className = "meta";
    const text = document.createElement("div");
    text.className = "text";
    text.append(name, meta);
    const label = document.createElement("label");
    label.append(radio, text);
    const detach = document.createElement("button");
    detach.type = "button";
    detach.textContent = t("flights.detach");
    const item = document.createElement("li");
    item.append(label, detach);
    // Clicks on the text reach the button, too, but without a press of their own.
    label.addEventListener("click", (e) => {
      if (!this.takesClick()) e.preventDefault();
    });
    radio.addEventListener("change", () => {
      const id = this.open?.record.id;
      if (id !== undefined) void this.act(id, () => api.flightChoose(id, recording));
    });
    detach.addEventListener("click", () => {
      const id = this.open?.record.id;
      const info = this.open?.flight?.recordings.find((one) => one.id === recording);
      if (id === undefined || !info || !this.takesClick()) return;
      const ask = t("flights.detach.confirm", {
        label: info.label,
        start: clock(info.start_ms),
        end: clock(info.end_ms),
      });
      void this.act(id, () => api.flightDetach(id, recording), { ask });
    });
    const row = { item, radio, name, meta, detach };
    this.rows.set(recording, row);
    return row;
  }
}

function timesKey({ flight, recording }: { flight: string; recording: string }): string {
  return `${flight} ${recording}`;
}

/** Whether typed times are not those of the recording, as they are shown. */
function differs({ texts }: { texts: Draft }, { start_ms, end_ms }: RecordingInfo): boolean {
  const [start, end] = texts.map((text) => text && withSeconds(text));
  return start !== localTime(start_ms, true) || end !== localTime(end_ms, true);
}

/** What the pilot should know about a recording. */
function hintOf({ note, corrected, damaged }: RecordingInfo): string {
  const hints: string[] = [];
  if (note === "no_takeoff" && !corrected) hints.push(t("flights.check_times"));
  if (note === "several_takeoffs") hints.push(t("flights.several_takeoffs"));
  if (damaged > 0) hints.push(t(`flights.damaged.${damaged === 1 ? "one" : "many"}`, { count: damaged }));
  return hints.join(" ");
}
