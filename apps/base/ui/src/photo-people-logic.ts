// Who is on a photo in large: where the frames of the faces are, what they are
// called, and what can be said of them. Pure and without the DOM.

// No run-time imports, so `node --test` can load it.

import type { FaceOnPhoto, Person } from "./api";

export interface Size {
  width: number;
  height: number;
}

export interface Box extends Size {
  left: number;
  top: number;
}

/** A frame is never smaller: faces of 40 pixels in a large photo could not be clicked. */
const LEAST = 22;
/** Between a face and its field, and between the field and the edge of the window. */
const GAP = 8;

const within = (n: number, least: number, most: number): number => Math.max(least, Math.min(n, most));

/** Where a picture of the size `natural` is in a box of the size `box` that shows all of it, as `object-fit: contain`. */
export function pictureBox(box: Size, natural: Size): Box {
  const scale = Math.min(box.width / natural.width, box.height / natural.height);
  const [width, height] = [natural.width * scale, natural.height * scale];
  return { left: (box.width - width) / 2, top: (box.height - height) / 2, width, height };
}

/** The frame of a face: `area` in fractions of the photo, which is at `photo`. */
export function frameBox(area: FaceOnPhoto["area"], photo: Box): Box {
  const [x, y, w, h] = area;
  const [left, width] = side(x, w, photo.width);
  const [top, height] = side(y, h, photo.height);
  return { left: photo.left + left, top: photo.top + top, width, height };
}

/** One side of a frame on a photo of the length `all`: its beginning and its length. */
function side(at: number, long: number, all: number): [number, number] {
  const [from, to] = [within(at, 0, 1) * all, within(at + long, 0, 1) * all];
  if (to - from >= LEAST) return [from, to - from];
  return [within((from + to - LEAST) / 2, 0, Math.max(0, all - LEAST)), LEAST];
}

/** Which frame lies over which: the smaller ones over the larger ones, from 1 on. */
export function levelsOf(frames: readonly Size[]): number[] {
  const order = frames.map(({ width, height }, at) => ({ at, size: width * height })).sort((a, b) => b.size - a.size);
  const levels: number[] = [];
  order.forEach(({ at }, level) => (levels[at] = level + 1));
  return levels;
}

/** Where the field of a face goes in the window: beside it, else below or above it. `below`: what it needs there for its suggestions. */
export function nextTo(face: Box, field: Size, room: Size, below: number): { left: number; top: number } {
  const lastLeft = room.width - GAP - field.width;
  const lastTop = room.height - GAP - field.height - below;
  const [right, bottom] = [face.left + face.width + GAP, face.top + face.height + GAP];
  const [before, above] = [face.left - GAP - field.width, face.top - GAP - field.height];
  const top = within(face.top, GAP, Math.max(GAP, lastTop));
  if (right <= lastLeft) return { left: right, top };
  if (before >= GAP) return { left: before, top };
  const left = within(face.left, GAP, Math.max(GAP, lastLeft));
  if (bottom <= lastTop) return { left, top: bottom };
  return { left, top: above >= GAP ? above : top };
}

/** Who is on the photo for sure, each once. */
export function namesOf(faces: readonly FaceOnPhoto[]): string[] {
  const names = new Map<string, string>();
  for (const { person, standing } of faces) if (person !== null && standing !== "unsure") names.set(person.id, person.name);
  return [...names.values()];
}

/** Those whose names are suggested for a face, of the open account only. */
export class KnownPersons {
  persons: Person[] = [];
  private asked = 0;
  private readonly overview: () => Promise<{ persons: Person[] }>;

  constructor(overview: () => Promise<{ persons: Person[] }>) {
    this.overview = overview;
  }

  /** If it fails, those that were known stay: a name can be typed all the same. */
  async read(): Promise<void> {
    const asked = ++this.asked;
    const answer = await this.overview().catch(() => null);
    if (asked === this.asked && answer !== null) this.persons = answer.persons;
  }

  /** Another account is open, or nobody is known any more. */
  reset(): void {
    this.asked++;
    this.persons = [];
  }
}

/** `named`: for sure. `asked`: perhaps the person. `ignored`: it does not matter. */
export type FaceState = "named" | "asked" | "ignored" | "unknown";

export function stateOf({ person, standing, ignored }: FaceOnPhoto): FaceState {
  if (ignored) return "ignored";
  if (person === null) return "unknown";
  return standing === "unsure" ? "asked" : "named";
}

/** What a button says of a face: that it is the person or not, that it does not matter, or that nothing was said. */
export type Says = "yes" | "no" | "ignore" | "undo";

export function saysOf(face: FaceOnPhoto): Says[] {
  const state = stateOf(face);
  const says: Says[] = [];
  if (state === "asked") says.push("yes");
  if (state === "asked" || state === "named") says.push("no");
  if (state !== "ignored") says.push("ignore");
  if (face.said) says.push("undo");
  return says;
}

export interface FaceCore {
  name(faces: string[], others: string[], name: string, insteadOf: string | null): Promise<unknown>;
  ignore(faces: string[], others: string[]): Promise<void>;
  answer(face: string, person: string, yes: boolean): Promise<void>;
  undo(face: string): Promise<void>;
}

/** The command behind an answer about `face` as the user saw it. `same`: two names are one. */
export function commandOf(core: FaceCore, seen: FaceOnPhoto, says: Says | "name", name: string, same: (a: string, b: string) => boolean): () => Promise<void> {
  const { face, person } = seen;
  if (says === "undo") return () => core.undo(face);
  if (says === "ignore") return () => core.ignore([face], []);
  if (says === "name") {
    const insteadOf = person !== null && !same(person.name, name) ? person.id : null;
    return async () => void (await core.name([face], [], name, insteadOf));
  }
  return async () => {
    if (person !== null) await core.answer(face, person.id, says === "yes");
  };
}
