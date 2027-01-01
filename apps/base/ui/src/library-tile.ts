/** The small picture in a tile of photos. */
import { make } from "./gear-form";
import { PHOTO_MISSING } from "./icons";

/** Shows the picture at `tile.dataset.url` once it is there, and a quiet sign if there is none. `lazy`: loads it once the tile comes into sight. */
export function loadTile(tile: HTMLElement, lazy = false): void {
  const picture = make("img");
  picture.alt = "";
  picture.decoding = "async";
  picture.draggable = false;
  const missing = tile.dataset.missing !== undefined;
  // Of a second try nothing is in the document that could come into sight.
  if (lazy && !missing) picture.loading = "lazy";
  picture.addEventListener("load", () => {
    delete tile.dataset.missing;
    if (missing) tile.replaceChildren(picture);
  });
  picture.addEventListener("error", () => {
    // Taken out of the document meanwhile.
    if (!picture.hasAttribute("src") || missing) return;
    tile.dataset.missing = "1";
    tile.innerHTML = PHOTO_MISSING;
  });
  picture.src = tile.dataset.url!;
  // Of a second try nothing is seen until it is there.
  if (!missing) tile.replaceChildren(picture);
}
