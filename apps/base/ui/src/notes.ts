/**
 * The notes of the selected tour: their list, the editor with playing and
 * transcribing voice notes, and the note pins on the map.
 */
import { api, mediaUrl, type MediaDetail, type TrackDetail } from "./api";
import { t } from "./i18n";
import { NOTE_ICONS, type NoteIcon } from "./icons";
import type { MapView, NotePin } from "./map";
import type { SpeechSettings } from "./speech";
import { clock, type ToursPanel } from "./tours";

/** What the notes need from the page around them. */
export interface NotesHost {
  showMessage(text: string): void;
  /** A notice that came by itself, e.g. when the field is left: it must not take away a message's button. */
  showNotice(text: string): void;
  showError(e: unknown): void;
}

/** How much of a note its line in the list shows. */
const PREVIEW_LENGTH = 60;
/** A text is saved this long after the last letter, also without leaving the field. */
const TYPING_PAUSE_MS = 1000;

export type FlushResult = "saved" | "failed" | "timeout";

/** What failed counts most: it will not save itself. */
export const worst = (results: readonly FlushResult[]): FlushResult =>
  (["failed", "timeout"] as const).find((result) => results.includes(result)) ?? "saved";

const $ = <T extends HTMLElement>(id: string): T => document.getElementById(id) as T;

const isNote = (media: MediaDetail) => media.record.kind !== "photo";

const hasAudio = ({ record }: MediaDetail) => record.kind === "voice" && record.file !== null;

function pinIcon(note: MediaDetail): NotePin["icon"] {
  if (!hasAudio(note)) return "text";
  return (note.record.text ?? "").trim() === "" ? "voice" : "both";
}

/** The pins of a tour's notes, with the same icons as in the list. A note without a place has none. */
export function notePins(detail: TrackDetail): NotePin[] {
  return detail.media.filter(isNote).flatMap((note) => {
    const { id, lat, lon } = note.record;
    return lat === null || lon === null ? [] : [{ id, lat, lon, icon: pinIcon(note) }];
  });
}

function preview(text: string): string {
  const letters = [...text.trim().replace(/\s+/g, " ")];
  return letters.length > PREVIEW_LENGTH ? `${letters.slice(0, PREVIEW_LENGTH).join("")}…` : letters.join("");
}

/** A text on its way to the core. It stays, marked as failed, if that fails. */
interface Edit {
  /** The tour of the note. */
  track: string;
  text: string;
  failed: boolean;
}

export class NotesTab {
  private detail: TrackDetail | null = null;
  /** The note in the editor. */
  private current: string | null = null;
  /** The text last put into or taken from the editor; anything else in it is a new edit. */
  private base = "";
  /** The note the editor was last filled for. */
  private filledFor: string | null = null;
  /** Texts the core does not have yet. */
  private readonly edits = new Map<string, Edit>();
  /** Saves run one after the other, so that the last edit wins. */
  private saves: Promise<void> = Promise.resolve();
  private edited = 0;
  private typingTimer: number | undefined;
  /** The note the player is for. */
  private audioFor: string | null = null;
  private readonly transcribing = new Set<string>();
  /** The tour each note on the map belongs to. */
  private owner = new Map<string, string>();
  /** The tours on the map. */
  private shown: TrackDetail[] = [];

  constructor(
    private readonly view: MapView,
    private readonly tours: ToursPanel,
    private readonly speech: SpeechSettings,
    private readonly host: NotesHost,
  ) {
    const text = $<HTMLTextAreaElement>("note-text");
    text.setAttribute("aria-label", t("notes.text"));
    text.addEventListener("change", () => this.save());
    text.addEventListener("blur", () => this.save());
    text.addEventListener("input", () => {
      this.renderButtons();
      window.clearTimeout(this.typingTimer);
      this.typingTimer = window.setTimeout(() => this.save(true), TYPING_PAUSE_MS);
    });
    $("note-new").addEventListener("click", this.action(() => this.add()));
    $("note-transcribe").addEventListener("click", this.action(() => this.transcribe()));
    $("note-delete-audio").addEventListener("click", this.action(() => this.deleteAudio()));
    $("note-delete").addEventListener("click", this.action(() => this.deleteCurrent()));
    speech.onChange(() => this.renderButtons());
    tours.onSelect((detail) => this.update(detail));
    tours.onDelete({ before: (id) => this.saveTour(id), after: (id) => this.dropTour(id) });
    tours.onShown((details) => {
      this.owner = new Map(details.flatMap((d) => d.media.filter(isNote).map((m) => [m.record.id, d.record.id])));
      this.shown = details;
      this.showPins();
    });
    view.onNotePin((id) => this.action(() => this.openFromPin(id))());
  }

  private showPins(): void {
    this.view.setNotePins(this.shown.flatMap(notePins));
  }

  /** Takes over a changed note, also on the map. */
  private replace(note: MediaDetail): void {
    this.tours.replaceMedia(note);
    this.showPins();
  }

  /** Leaving the "Touren" section saves the text and stops the voice. */
  setActive(active: boolean): void {
    if (active) return;
    this.save();
    $("note-audio").querySelector("audio")?.pause();
  }

  /** The selected tour or its notes changed. */
  private update(detail: TrackDetail | null): void {
    // Belongs to the tour shown until now, so it comes before the switch.
    if (detail?.record.id !== this.detail?.record.id) {
      this.save();
      this.current = null;
    }
    this.detail = detail;
    if (this.current !== null && !this.find(this.current)) this.current = null;
    this.render();
  }

  private find(id: string | null): MediaDetail | undefined {
    return this.detail?.media.find((media) => media.record.id === id && isNote(media));
  }

  private textOf(note: MediaDetail): string {
    return this.edits.get(note.record.id)?.text ?? note.record.text ?? "";
  }

  private open(id: string): void {
    if (!this.find(id)) return;
    if (id !== this.current) this.save();
    this.current = id;
    this.render();
    document.querySelector(`#note-list li[data-id="${id}"]`)?.scrollIntoView({ block: "nearest" });
    // The program or the model may have been installed meanwhile.
    this.speech.refresh().catch((e) => this.host.showError(e));
  }

  private async openFromPin(id: string): Promise<void> {
    const tour = this.owner.get(id);
    if (tour !== undefined && tour !== this.detail?.record.id) await this.tours.select(tour);
    this.tours.showTab("notes");
    this.open(id);
  }

  /**
   * Saves everything that is not in the core yet, before the window closes.
   * Waits at most `timeoutMs`, as a save may never return.
   */
  async flush(timeoutMs: number): Promise<FlushResult> {
    this.save(true);
    for (const [id, edit] of [...this.edits]) {
      if (edit.failed) this.write(id, edit.track, edit.text);
    }
    const done = this.saves.then((): FlushResult => (this.edits.size === 0 ? "saved" : "failed"));
    let timer: number | undefined;
    const timeout = new Promise<FlushResult>((resolve) => {
      timer = window.setTimeout(() => resolve("timeout"), timeoutMs);
    });
    return Promise.race([done, timeout]).finally(() => window.clearTimeout(timer));
  }

  /** Counts the edits, but not further tries to save one. */
  newEdits(): number {
    return this.edited;
  }

  /** Finishes the saves of a tour about to be deleted. */
  private async saveTour(id: string): Promise<boolean> {
    if (this.detail?.record.id === id) this.save(true);
    await this.saves;
    return true;
  }

  /** Drops what is left of a deleted tour, also what was typed while it was deleted. */
  private dropTour(id: string): void {
    for (const [note, { track }] of [...this.edits]) {
      if (track === id) this.edits.delete(note);
    }
    if (this.detail?.record.id !== id) return;
    window.clearTimeout(this.typingTimer);
    this.current = null;
    this.render();
  }

  /** Saves the text in the editor if it was edited; `quiet`: says nothing about an empty one. */
  private save(quiet = false): void {
    window.clearTimeout(this.typingTimer);
    const note = this.find(this.current);
    if (!note || this.filledFor !== note.record.id) return;
    const { id, kind, file, track_id } = note.record;
    const text = $<HTMLTextAreaElement>("note-text").value;
    const before = this.edits.get(id);
    if (text === this.base && !before?.failed) return;
    if (!before && text === (note.record.text ?? "")) {
      this.base = text;
      return;
    }
    // Without its recording, a voice note has nothing but its text either.
    if ((kind === "text" || file === null) && text.trim() === "") {
      if (!quiet) this.host.showNotice(t("notes.text_required"));
      return;
    }
    if (text !== this.base) this.edited += 1;
    this.base = text;
    this.write(id, track_id, text);
    this.updatePage(() => this.render());
  }

  /** Puts a text in the line of saves. */
  private write(id: string, track: string, text: string): void {
    const edit: Edit = { track, text, failed: false };
    this.edits.set(id, edit);
    // Whatever goes wrong with one save, the next ones go on.
    this.saves = this.saves.then(() => this.store(id, edit)).catch((e) => api.log("error", String(e)));
  }

  private async store(id: string, edit: Edit): Promise<void> {
    // Replaced by a newer text, or its note is gone.
    const wanted = () => this.edits.get(id) === edit;
    if (!wanted()) return;
    try {
      const saved = await api.mediaSetText(id, edit.text);
      if (wanted()) this.edits.delete(id);
      this.updatePage(() => this.replace(saved));
    } catch (e) {
      if (wanted()) {
        edit.failed = true;
        this.updatePage(() => this.host.showError(e));
      }
    }
    this.updatePage(() => this.render());
  }

  /** Updates the page for a save; a fault in that must not get in the way of saving. */
  private updatePage(update: () => void): void {
    try {
      update();
    } catch (e) {
      api.log("error", `notes: ${String(e)}`);
    }
  }

  /** Saves and waits for it; `false` if the text of `id` could not be saved. */
  private async saved(id: string): Promise<boolean> {
    this.save();
    await this.saves;
    return !this.edits.has(id);
  }

  private async add(): Promise<void> {
    const track = this.detail?.record.id;
    if (track === undefined) return;
    const button = $<HTMLButtonElement>("note-new");
    button.disabled = true;
    try {
      this.save();
      const note = await api.noteAdd(track, this.tours.selectedSection(), t("notes.new_text"));
      await this.tours.reload();
      if (!this.find(note.record.id)) return;
      this.open(note.record.id);
      $<HTMLTextAreaElement>("note-text").focus();
      $<HTMLTextAreaElement>("note-text").select();
    } finally {
      button.disabled = false;
    }
  }

  private async transcribe(): Promise<void> {
    const id = this.current;
    if (id === null || this.transcribing.has(id)) return;
    // From here on nothing more can be typed, as the transcript would replace it.
    this.transcribing.add(id);
    try {
      this.render();
      if (!(await this.saved(id))) return;
      const note = this.find(id);
      if (!note) return;
      if (this.textOf(note).trim() !== "" && !(await this.tours.confirm(t("notes.transcribe.confirm")))) return;
      this.replace(await api.mediaTranscribe(id));
    } finally {
      this.transcribing.delete(id);
      this.render();
    }
  }

  private async deleteAudio(): Promise<void> {
    const id = this.current;
    if (id === null || !(await this.tours.confirm(t("notes.delete_audio.confirm")))) return;
    if (!(await this.saved(id))) return;
    this.replace(await api.mediaDeleteAudio(id));
    this.render();
  }

  private async deleteCurrent(): Promise<void> {
    const id = this.current;
    if (id === null || !(await this.tours.confirm(t("notes.delete_confirm")))) return;
    // A save still running or waiting for a pause would fail on the deleted note.
    window.clearTimeout(this.typingTimer);
    await this.saves;
    await api.mediaDelete(id);
    this.edits.delete(id);
    if (this.current === id) this.current = null;
    await this.tours.reload();
  }

  private render(): void {
    this.renderList();
    this.renderEditor();
  }

  /**
   * Updates the lines in place. Leaving the text field saves and renders between
   * the press and the release of the mouse; a replaced line would lose the click.
   */
  private renderList(): void {
    const list = $("note-list");
    const notes = this.detail?.media.filter(isNote) ?? [];
    $("note-none").hidden = notes.length > 0;
    const known = new Map(
      [...list.querySelectorAll<HTMLElement>("li[data-id]")].map((item) => [item.dataset.id, item]),
    );
    const items = notes.map((note) => {
      const item = known.get(note.record.id) ?? this.listItem(note);
      item.classList.toggle("selected", note.record.id === this.current);
      const text = preview(this.textOf(note));
      item.querySelector(".text")!.textContent =
        text === "" && note.record.kind === "voice" ? t("notes.untranscribed") : text;
      // A voice note has its recording, its text or both.
      const shown: Record<NoteIcon, boolean> = { voice: hasAudio(note), text: !hasAudio(note) || text !== "" };
      for (const icon of item.querySelectorAll<HTMLElement>("[data-icon]")) {
        icon.hidden = !shown[icon.dataset.icon as NoteIcon];
      }
      return item;
    });
    if (items.length !== list.children.length || items.some((item, i) => item !== list.children[i])) {
      list.replaceChildren(...items);
    }
  }

  private listItem(note: MediaDetail): HTMLElement {
    const { id, kind, time_ms } = note.record;
    const item = document.createElement("li");
    item.dataset.id = id;
    item.dataset.kind = kind;
    // Both are there from the start and only shown or hidden, see `renderList`.
    const icons = document.createElement("span");
    icons.className = "icon";
    for (const name of ["voice", "text"] as const) {
      const icon = document.createElement("span");
      icon.dataset.icon = name;
      icon.innerHTML = NOTE_ICONS[name];
      icons.append(icon);
    }
    const time = document.createElement("span");
    time.className = "meta";
    time.textContent = time_ms === null ? "" : clock(time_ms);
    const text = document.createElement("span");
    text.className = "text";
    item.append(icons, time, text);
    item.addEventListener("click", () => this.open(id));
    return item;
  }

  private renderEditor(): void {
    const note = this.find(this.current);
    const text = $<HTMLTextAreaElement>("note-text");
    $("note-editor").hidden = !note;
    this.renderAudio(note);
    if (!note) {
      this.filledFor = null;
      return;
    }
    const { id } = note.record;
    const saved = this.textOf(note);
    // What is being typed stays as it is, also blanks, which the core keeps as no text.
    const blank = text.value.trim() === "" && saved === "";
    if (this.filledFor !== id || (text.value === this.base && !blank)) {
      this.base = saved;
      if (this.filledFor !== id || text.value !== this.base) text.value = this.base;
      this.filledFor = id;
    }
    // Its result would replace what is typed meanwhile.
    text.readOnly = this.transcribing.has(id);
    this.renderButtons();
  }

  /**
   * The player stays while the note keeps its audio, so that it goes on
   * playing. A recording whose file is not on this computer yet has none.
   */
  private renderAudio(note: MediaDetail | undefined): void {
    const playable = note?.record.kind === "voice" && note.record.file !== null && note.file_state === "here";
    const id = playable ? note.record.id : null;
    if (id === this.audioFor) return;
    this.audioFor = id;
    const holder = $("note-audio");
    const old = holder.querySelector("audio");
    if (old) {
      // A player goes on playing after it left the page.
      old.pause();
      if (old.src !== "") URL.revokeObjectURL(old.src);
    }
    holder.replaceChildren();
    if (id === null) return;
    const audio = document.createElement("audio");
    audio.controls = true;
    audio.preload = "metadata";
    holder.append(audio);
    this.loadAudio(audio, id).catch((e) => this.host.showError(e));
  }

  /**
   * WebKitGTK's player refuses the `media` scheme itself (pictures and `fetch`
   * may use it), so the short recording is fetched and played from memory.
   */
  private async loadAudio(audio: HTMLAudioElement, id: string): Promise<void> {
    const response = await fetch(mediaUrl(id));
    if (!response.ok) throw new Error(`voice note: ${response.status}`);
    const data = await response.blob();
    // Another note may be open by now.
    if (audio.isConnected) audio.src = URL.createObjectURL(data);
  }

  private renderButtons(): void {
    const note = this.find(this.current);
    if (!note) return;
    const { id, kind, file } = note.record;
    const voice = kind === "voice";
    const busy = this.transcribing.has(id);
    const transcribe = $<HTMLButtonElement>("note-transcribe");
    const reason = this.whyNotTranscribe(file !== null);
    // WebKit may show no tooltip for a disabled button, so its wrapper has it too.
    const wrapper = $("note-transcribe-wrap");
    wrapper.hidden = !voice;
    wrapper.title = reason;
    transcribe.title = reason;
    transcribe.disabled = busy || reason !== "";
    transcribe.textContent = t(busy ? "notes.transcribing" : "notes.transcribe");
    $("note-delete-audio").hidden = !voice || file === null || $<HTMLTextAreaElement>("note-text").value.trim() === "";
    $<HTMLButtonElement>("note-delete-audio").disabled = busy;
    $<HTMLButtonElement>("note-delete").disabled = busy;
  }

  /** Why a voice note cannot be transcribed; empty if it can. */
  private whyNotTranscribe(hasAudio: boolean): string {
    const status = this.speech.status();
    if (!hasAudio) return t("error.media_no_audio");
    if (!status) return t("notes.transcribe.checking");
    if (status.program === null) return t("error.whisper_missing");
    if (!status.model) return t("error.whisper_model_missing");
    return "";
  }

  /** Runs a user action and reports failures in the message line. */
  private action(run: () => Promise<void>): () => void {
    return () => {
      this.host.showMessage("");
      run().catch((e) => this.host.showError(e));
    };
  }
}
