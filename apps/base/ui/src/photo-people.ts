/**
 * Who is on a photo in large, under "Fotos" and in "Touren": the names below
 * it, and with "Gesichter zeigen" a frame around each face, which opens the
 * field to name it.
 */
import { isCommandError, people, type FaceOnPhoto, type FacesState, type LibraryHit } from "./api";
import { button, make } from "./gear-form";
import { t } from "./i18n";
import { keyOf, Soon } from "./library-logic";
import { pressOnce, say } from "./people-cards";
import { peopleProblem, personNamed, saidIgnored, saidNamed, type Known } from "./people-logic";
import { calledOf, FaceField } from "./photo-face-field";
import { commandOf, frameBox, namesOf, pictureBox, stateOf, type Says } from "./photo-people-logic";
import { ShownLabel } from "./photo-search-logic";

/** While faces are searched, those of the photo are asked for again so often at most. */
const AGAIN_MS = 4000;

/** "Gesichter zeigen" is on: in both views, as long as Base runs. */
let framesOn = false;

export interface PhotoPeopleHost {
  /** Stores what the user said of a face, after all that was said before; fails as it does. */
  store(face: string, run: () => Promise<void>): Promise<void>;
  /** The focus was on something that went. */
  focusLost?(): void;
  showError(e: unknown): void;
}

export class PhotoPeople {
  /** The names and the button; stands below the photo. */
  readonly el = make("div", "photo-people");
  /** The frames; stands over the photo, in something that has a place of its own. */
  readonly layer = make("div", "photo-faces");
  private readonly names = make("ul", "photo-people-names");
  private readonly toggle: HTMLButtonElement;
  private readonly live = make("p", "unseen");
  private readonly frames = new Map<string, HTMLButtonElement>();
  private readonly asked: ShownLabel<FaceOnPhoto[]>;
  private readonly again = new Soon(AGAIN_MS, async () => this.asked.again());
  private readonly sizes = new ResizeObserver(() => this.fit());
  private image: HTMLImageElement | null = null;
  private hit: LibraryHit | null = null;
  /** Counts the photos: what comes late for another one is dropped. */
  private turn = 0;
  private faces: FaceOnPhoto[] = [];
  private field: FaceField | null = null;
  /** Something is being stored. */
  private busy = false;
  private persons: readonly Known[] = [];

  /** `id`: of the button and, with `-people`, of the names. */
  constructor(
    id: string,
    private readonly host: PhotoPeopleHost,
  ) {
    this.asked = new ShownLabel<FaceOnPhoto[]>({
      ask: () => this.ask(this.hit!),
      wait: () => {
        // The names leave their room, so that the photo does not jump.
        this.names.style.visibility = "hidden";
      },
      show: (faces) => this.show(faces ?? []),
    });
    this.toggle = button(`${id}-faces`, t("people.frames"));
    this.toggle.addEventListener("click", () => {
      framesOn = !framesOn;
      this.draw();
    });
    this.el.id = `${id}-people`;
    this.el.hidden = this.layer.hidden = true;
    this.names.setAttribute("aria-label", t("people.on_photo"));
    this.names.setAttribute("aria-live", "polite");
    this.live.setAttribute("role", "status");
    this.el.append(this.names, this.toggle, this.live);
    // The focus comes back to a face while the key that answered is still down.
    pressOnce(this.layer);
    pressOnce(this.el);
  }

  /** This photo is in large now; `null`: none is. The same one again: something about it may be new. */
  of(hit: LibraryHit | null): void {
    if (hit === null || this.hit === null || keyOf(hit) !== keyOf(this.hit)) {
      this.turn++;
      this.busy = false;
      this.again.drop();
      this.close(false);
      this.faces = [];
      this.live.textContent = "";
      this.keepFocus(() => this.drawFrames());
    }
    this.hit = hit;
    this.asked.of(hit && keyOf(hit));
    if (hit !== null) return;
    this.el.hidden = true;
    this.names.replaceChildren();
  }

  /** The view is about to close. */
  leave(): void {
    this.close(this.field?.el.contains(document.activeElement) === true);
  }

  /** The picture that shows the photo, also if another one takes its place. */
  picture(image: HTMLImageElement): void {
    if (image === this.image) return;
    this.sizes.disconnect();
    this.image = image;
    this.sizes.observe(image);
    // Its shape is known then.
    for (const told of ["load", "error"]) image.addEventListener(told, () => image === this.image && this.fit());
    this.fit();
  }

  /** `faces:run`. */
  facesTold({ running, model }: FacesState): void {
    if (this.hit === null || model === "loading") return;
    if (running === null) this.asked.again();
    else this.again.soon();
  }

  /** Another account is open, or none. */
  reset(): void {
    this.of(null);
    this.persons = [];
  }

  /** After a fault what is known stays. */
  private async ask(hit: LibraryHit): Promise<FaceOnPhoto[]> {
    const { turn } = this;
    try {
      return await people.onPhoto(hit);
    } catch (e) {
      return turn === this.turn && !(isCommandError(e) && e.code === "not_found") ? this.faces : [];
    }
  }

  private show(faces: FaceOnPhoto[]): void {
    if (this.hit === null) return;
    this.faces = faces;
    this.names.style.visibility = "";
    const names = namesOf(faces);
    if (JSON.stringify(names) !== JSON.stringify([...this.names.children].map((name) => name.textContent))) {
      this.names.replaceChildren(...names.map((name) => make("li", "photo-people-name", name)));
    }
    this.draw();
  }

  private draw(): void {
    this.keepFocus(() => {
      // Once there it keeps its room while the photos turn.
      if (this.faces.length > 0) this.el.hidden = false;
      this.toggle.hidden = this.faces.length === 0;
      this.toggle.setAttribute("aria-pressed", String(framesOn));
      this.drawFrames();
    });
  }

  /** If the button or the face with the focus goes, something else gets it. */
  private keepFocus(change: () => void): void {
    const focused = document.activeElement as HTMLElement | null;
    const own = focused !== null && (focused === this.toggle || this.layer.contains(focused));
    change();
    if (own && focused.getClientRects().length === 0) this.focusTop();
  }

  // --- frames -------------------------------------------------------------------

  /** Frames that are there stay, so that the focus does. */
  private drawFrames(): void {
    const shown = framesOn ? this.faces : [];
    const there = new Set(shown.map(({ face }) => face));
    for (const [face, frame] of this.frames) {
      if (there.has(face)) continue;
      if (this.field?.seen.face === face) this.close(false);
      frame.remove();
      this.frames.delete(face);
    }
    let before = this.layer.firstElementChild;
    for (const face of shown) {
      const frame = this.frames.get(face.face) ?? this.newFrame(face.face);
      const called = calledOf(face);
      const state = stateOf(face);
      frame.dataset.state = state;
      frame.title = called;
      frame.setAttribute("aria-label", called);
      const name = face.person?.name ?? "";
      say(frame.firstElementChild as HTMLElement, state === "asked" ? t("people.face.asked.short", { name }) : name);
      if (frame === before) before = before.nextElementSibling;
      else this.layer.insertBefore(frame, before);
    }
    this.fit();
  }

  private newFrame(face: string): HTMLButtonElement {
    const frame = button("", "");
    frame.removeAttribute("id");
    frame.className = "photo-face";
    frame.dataset.face = face;
    frame.setAttribute("aria-haspopup", "dialog");
    frame.setAttribute("aria-expanded", "false");
    frame.append(make("span"));
    // Not the second click of a double click, which would close what the first one opened.
    frame.addEventListener("click", (e) => e.detail <= 1 && this.open(face));
    this.frames.set(face, frame);
    return frame;
  }

  /** Puts the frames where the faces are in the picture as it is drawn now. */
  private fit(): void {
    const { image, layer } = this;
    // While another picture is loaded, the last one may still be in sight.
    const is = image !== null && image.isConnected && image.complete && image.naturalWidth > 0;
    layer.hidden = !is || this.frames.size === 0;
    if (layer.hidden || image === null) return;
    const [at, from] = [image.getBoundingClientRect(), layer.getBoundingClientRect()];
    const photo = pictureBox(at, { width: image.naturalWidth, height: image.naturalHeight });
    photo.left += at.left - from.left;
    photo.top += at.top - from.top;
    for (const { face, area } of this.faces) {
      const frame = this.frames.get(face);
      if (frame === undefined) continue;
      const box = frameBox(area, photo);
      for (const side of ["left", "top", "width", "height"] as const) frame.style[side] = `${box[side]}px`;
      // Below the last faces there is no room for a name.
      frame.toggleAttribute("data-low", box.top + box.height + 20 > photo.top + photo.height);
    }
    this.field?.place();
  }

  // --- the field ----------------------------------------------------------------

  private open(face: string): void {
    const same = this.field?.seen.face === face;
    this.close(same);
    const seen = this.faces.find((own) => own.face === face);
    const frame = this.frames.get(face);
    if (same || seen === undefined || frame === undefined) return;
    void this.readPersons();
    frame.setAttribute("aria-expanded", "true");
    const field: FaceField = new FaceField(seen, () => frame.getBoundingClientRect(), {
      persons: () => this.persons,
      said: (says, name) => void this.said(field, says, name),
      close: (focus) => this.close(focus),
    });
    this.field = field;
    field.open();
  }

  /** `focus`: back to the face it belongs to. */
  private close(focus: boolean): void {
    const { field } = this;
    if (field === null) return;
    this.field = null;
    field.remove();
    const frame = this.frames.get(field.seen.face);
    frame?.setAttribute("aria-expanded", "false");
    if (!focus) return;
    if (frame && frame.getClientRects().length > 0) frame.focus({ preventScroll: true });
    else this.focusTop();
  }

  private focusTop(): void {
    if (this.toggle.getClientRects().length > 0) this.toggle.focus({ preventScroll: true });
    else this.host.focusLost?.();
  }

  private async said(field: FaceField, says: Says | "name", typed: string): Promise<void> {
    // One after the other, and nothing twice.
    if (this.busy) return;
    this.busy = true;
    const { turn } = this;
    const known = personNamed(this.persons, typed)?.name ?? typed;
    const same = (a: string, b: string) => personNamed([{ id: "", name: a }], b) !== null;
    field.tell("");
    try {
      await this.host.store(field.seen.face, commandOf(people, field.seen, says, typed, same));
    } catch (e) {
      if (turn !== this.turn || field !== this.field) {
        // Nobody would hear of it.
        this.host.showError(e);
      } else {
        field.tell(t("people.said.failed", { problem: peopleProblem(isCommandError(e) ? e.code : "", "error.unknown") }));
      }
      if (turn === this.turn) {
        this.busy = false;
        this.asked.again();
      }
      return;
    }
    if (turn !== this.turn) return;
    this.busy = false;
    const name = field.seen.person?.name ?? "";
    const texts = {
      name: () => saidNamed(known, 1), yes: () => saidNamed(name, 1), no: () => t("people.said.no", { name }),
      ignore: () => saidIgnored(1), undo: () => t("people.undone"),
    };
    const text = texts[says]();
    this.live.textContent = text === this.live.textContent ? `${text}\u00a0` : text;
    if (field === this.field) this.close(true);
    this.asked.again();
  }

  /** Those whose names are suggested. Without them a name can be typed all the same. */
  private async readPersons(): Promise<void> {
    const { turn } = this;
    try {
      const { persons } = await people.overview();
      if (turn === this.turn) this.persons = persons;
    } catch {
      // Those that were known stay.
    }
  }
}

/** For the photos of a tour, in the view over the map. */
export function peopleOfTourPhotos(host: PhotoPeopleHost): PhotoPeople {
  const made = new PhotoPeople("photo", host);
  const image = document.getElementById("photo-image") as HTMLImageElement;
  image.after(made.layer);
  document.getElementById("photo-label")!.after(made.el);
  made.picture(image);
  return made;
}
