// "Person hinzufügen": the photos somebody chose, the faces on them, and which
// are still to be chosen. Without the DOM.

// No run-time imports, so `node --test` can load it.

import type { ChosenFace, FacesState, FoundFace } from "./api";
import type { MessageKey } from "./i18n";

/** As in the core: so many faces can be added at once, and each photo gives one. */
export const MOST_PHOTOS = 20;

export interface AddPhoto {
  path: string;
  /** The name of its file. */
  name: string;
  /** `none`: without a face. */
  state: "waits" | "looks" | "found" | "none" | "failed";
  /** Those that can be seen. */
  faces: FoundFace[];
  /** The `index` of the face that is meant. */
  chosen: number | null;
  /** A code: why it could not be looked at. */
  problem: string | null;
}

export const fileName = (path: string): string => path.slice(Math.max(path.lastIndexOf("/"), path.lastIndexOf("\\")) + 1);

export class AddDraft {
  photos: AddPhoto[] = [];

  /** `false`: there are too many, and the last ones were left out. */
  add(paths: readonly string[]): boolean {
    const known = new Set(this.photos.map(({ path }) => path));
    const fresh = [...new Set(paths)].filter((path) => !known.has(path));
    const room = MOST_PHOTOS - this.photos.length;
    for (const path of fresh.slice(0, room)) {
      this.photos.push({ path, name: fileName(path), state: "waits", faces: [], chosen: null, problem: null });
    }
    return fresh.length <= room;
  }

  remove(photo: AddPhoto): void {
    this.photos = this.photos.filter((own) => own !== photo);
  }

  /** The photos nobody looked at yet, which are looked at from now on. */
  toLook(): AddPhoto[] {
    const photos = this.photos.filter(({ state }) => state === "waits");
    for (const photo of photos) photo.state = "looks";
    return photos;
  }

  /** The core does not know any more what is on the photos. */
  again(): void {
    for (const photo of this.photos) if (photo.state === "found") Object.assign(photo, { state: "waits", faces: [], chosen: null });
  }

  found(photo: AddPhoto, faces: readonly FoundFace[]): void {
    photo.faces = faces.filter(({ picture }) => picture !== "");
    photo.state = photo.faces.length === 0 ? "none" : "found";
    // The only one is meant. Not one that is left because others cannot be seen.
    if (faces.length === 1) photo.chosen = photo.faces[0]?.index ?? null;
  }

  failed(photo: AddPhoto, code: string): void {
    photo.state = code === "no_face" ? "none" : "failed";
    photo.problem = code === "no_face" ? null : code;
  }

  /** There is no picture of this face: nobody can tell who it is. */
  unseen(photo: AddPhoto, index: number): void {
    photo.faces = photo.faces.filter((face) => face.index !== index);
    if (photo.chosen === index) photo.chosen = null;
    if (photo.faces.length === 0) photo.state = "none";
  }

  choose(photo: AddPhoto, index: number): void {
    photo.chosen = index;
  }

  looking(): boolean {
    return this.photos.some(({ state }) => state === "waits" || state === "looks");
  }

  /** On so many photos the user still has to say which face is meant. */
  toChoose(): number {
    return this.photos.filter(({ state, chosen }) => state === "found" && chosen === null).length;
  }

  chosen(): ChosenFace[] {
    return this.photos.flatMap(({ path, chosen }) => (chosen === null ? [] : [{ path, index: chosen }]));
  }

  /** All but the name is there. */
  isReady(): boolean {
    return !this.looking() && this.toChoose() === 0 && this.chosen().length > 0;
  }
}

/** Whether persons can be added, and if not, why; without a reason it is not known yet. */
export function whyNot(state: Pick<FacesState, "model" | "on"> | null): { can: boolean; why: MessageKey | null } {
  if (state === null) return { can: false, why: null };
  if (state.model === "loading") return { can: false, why: "people.add.loading" };
  if (state.model !== "ready") return { can: false, why: "people.add.no_model" };
  return state.on ? { can: true, why: null } : { can: false, why: "people.add.off" };
}
