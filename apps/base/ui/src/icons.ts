/**
 * Icons drawn after Lucide (https://lucide.dev, ISC licence). The shared set
 * (rail, rows of the overviews, "⋯") comes from `design/icons.ts`; notes: mic, pencil; photo view: x,
 * chevron-left, chevron-right, trash-2; sync state of a tour: check,
 * arrow-up, cloud-download, circle-alert; the row "Körperdaten": activity;
 * the area "Kreativ": book-image; a photo without a picture: image-off;
 * photo folders: folder; the list of a review: chevron-right, grip-vertical.
 */
import { ZG_ICONS, type ZgIcon } from "./design/icons";
import type { ViewName } from "./shell";

const svg = (body: string, size = 22) =>
  `<svg xmlns="http://www.w3.org/2000/svg" width="${size}" height="${size}" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true">${body}</svg>`;

/** An icon of the shared set (`design/icons.json`) as an SVG string. */
export function icon(name: ZgIcon, size = 22): string {
  return svg(ZG_ICONS[name], size);
}

const CREATIVE_BODY =
  '<path d="M4 19.5v-15A2.5 2.5 0 0 1 6.5 2H19a1 1 0 0 1 1 1v18a1 1 0 0 1-1 1H6.5a1 1 0 0 1 0-5H20"/><path d="m20 13.7-2.1-2.1a2 2 0 0 0-2.8 0L9.7 17"/><circle cx="10" cy="8" r="2"/>';

const FOLDER_BODY =
  '<path d="M20 20a2 2 0 0 0 2-2V8a2 2 0 0 0-2-2h-7.9a2 2 0 0 1-1.69-.9L9.6 3.9A2 2 0 0 0 7.93 3H4a2 2 0 0 0-2 2v13a2 2 0 0 0 2 2Z"/>';

/** On the tile of a photo that lies in a photo folder. */
export const FOLDER_MARK = svg(FOLDER_BODY, 12);

/** The areas of the rail, 20 px above their names. */
export const ICONS: Record<ViewName, string> = {
  plan: icon("route", 20),
  tours: icon("tour", 20),
  stats: icon("stats", 20),
  creative: svg(CREATIVE_BODY, 20),
  photos: icon("photo", 20),
  gear: icon("gear", 20),
  messages: icon("messages", 20),
  maps: icon("map", 20),
  settings: icon("settings", 20),
};

/** In place of a photo of the area "Fotos" that has no picture. */
export const PHOTO_MISSING = svg(
  '<path d="m2 2 20 20"/><path d="M10.41 10.41a2 2 0 1 1-2.83-2.83"/><path d="M13.5 13.5 6 21"/><path d="m18 12 3 3"/><path d="M3.59 3.59A1.99 1.99 0 0 0 3 5v14a2 2 0 0 0 2 2h14c.55 0 1.052-.22 1.41-.59"/><path d="M21 15V5a2 2 0 0 0-2-2H9"/>',
  24,
);

/** Before a chapter in the list of a review: turned down while it is open. */
export const FOLD = svg('<path d="m9 18 6-6-6-6"/>', 16);
/** A day is dragged by it. */
export const GRIP = svg(
  '<circle cx="9" cy="12" r="1"/><circle cx="9" cy="5" r="1"/><circle cx="9" cy="19" r="1"/><circle cx="15" cy="12" r="1"/><circle cx="15" cy="5" r="1"/><circle cx="15" cy="19" r="1"/>',
  16,
);

/** The rows of "Einstellungen". */
export const SETTINGS_ICONS = {
  account: icon("account", 18),
  connections: icon("connections", 18),
  speech: icon("speech", 18),
  advanced: icon("advanced", 18),
  about: icon("about", 18),
  body: svg('<path d="M22 12h-4l-3 9L9 3l-3 9H2"/>', 18),
  "creative-models": svg(CREATIVE_BODY, 18),
  folders: svg(FOLDER_BODY, 18),
  people: svg(
    '<path d="M16 21v-2a4 4 0 0 0-4-4H6a4 4 0 0 0-4 4v2"/><circle cx="9" cy="7" r="4"/><path d="M22 21v-2a4 4 0 0 0-3-3.87"/><path d="M16 3.13a4 4 0 0 1 0 7.75"/>',
    18,
  ),
};

/** The rows of "Karten". */
export const MAPS_ICONS = {
  regions: icon("map", 18),
  build: icon("build", 18),
  airspace: icon("airspace", 18),
};

export type NoteIcon = "voice" | "text";

/** Outlines of the note icons in a box of 24 × 24, also drawn into the pins on the map. */
export const NOTE_PATHS: Record<NoteIcon, string[]> = {
  voice: ["M12 2a3 3 0 0 0-3 3v7a3 3 0 0 0 6 0V5a3 3 0 0 0-3-3Z", "M19 10v2a7 7 0 0 1-14 0v-2", "M12 19v3"],
  text: [
    "M21.174 6.812a1 1 0 0 0-3.986-3.987L3.842 16.174a2 2 0 0 0-.5.83l-1.321 4.352a.5.5 0 0 0 .623.622l4.353-1.32a2 2 0 0 0 .83-.497z",
    "m15 5 4 4",
  ],
};

/** Like the photo of the shared set, as outlines alone for the markers of a preview on the map. */
export const PHOTO_PATHS = [
  "M5 3h14a2 2 0 0 1 2 2v14a2 2 0 0 1-2 2H5a2 2 0 0 1-2-2V5a2 2 0 0 1 2-2z",
  "M11 9a2 2 0 1 1-4 0 2 2 0 0 1 4 0z",
  "m21 15-3.086-3.086a2 2 0 0 0-2.828 0L6 21",
];

const noteSvg = (icon: NoteIcon) => svg(NOTE_PATHS[icon].map((d) => `<path d="${d}"/>`).join(""), 16);

export const NOTE_ICONS: Record<NoteIcon, string> = { voice: noteSvg("voice"), text: noteSvg("text") };

export const PHOTO_ICONS = {
  close: svg('<path d="M18 6 6 18"/><path d="m6 6 12 12"/>', 16),
  prev: svg('<path d="m15 18-6-6 6-6"/>', 16),
  next: svg('<path d="m9 18 6-6-6-6"/>', 16),
  delete: svg(
    '<path d="M3 6h18"/><path d="M19 6v14a2 2 0 0 1-2 2H7a2 2 0 0 1-2-2V6"/><path d="M8 6V4a2 2 0 0 1 2-2h4a2 2 0 0 1 2 2v2"/><path d="M10 11v6"/><path d="M14 11v6"/>',
    16,
  ),
};

/** Takes a photo out of the book of a year, and in again. */
export const ICONS_OF_PHOTO = { out: PHOTO_ICONS.close, in: icon("plus", 16) };

/** The states of a message: waiting for the server, not sent. */
export const MESSAGE_ICONS = {
  pending: svg('<circle cx="12" cy="12" r="10"/><path d="M12 6v6l4 2"/>', 12),
  failed: svg('<circle cx="12" cy="12" r="10"/><path d="M12 8v4"/><path d="M12 16h.01"/>', 12),
};

const LIVE_BODY =
  '<circle cx="12" cy="12" r="2.4" fill="currentColor"/><path d="M7.8 16.2a6 6 0 0 1 0-8.4"/><path d="M16.2 7.8a6 6 0 0 1 0 8.4"/><path d="M4.9 19.1a10 10 0 0 1 0-14.2"/><path d="M19.1 4.9a10 10 0 0 1 0 14.2"/>';

/** What a message carries: in its bubble, in the menu of "+", in the box of a picture. */
export const ATTACHMENT_ICONS = {
  plus: icon("plus", 18),
  image: icon("photo", 18),
  point: icon("pin", 18),
  route: icon("route", 18),
  tour: icon("tour", 18),
  unknown: icon("file", 18),
  /** Somebody sends the live position: on the button at the name, and beside the name in the list. */
  live: svg(LIVE_BODY, 17),
  map: icon("map", 17),
  taken: svg('<path d="M20 6 9 17l-5-5"/>', 14),
  chosen: svg('<path d="M20 6 9 17l-5-5"/>', 18),
  /** Where a tour was taken over from. */
  origin: icon("messages", 14),
  boxImage: icon("photo", 24),
  boxWaiting: svg('<circle cx="12" cy="12" r="10"/><path d="M12 6v6l4 2"/>', 24),
  boxFailed: svg('<circle cx="12" cy="12" r="10"/><path d="M12 8v4"/><path d="M12 16h.01"/>', 24),
};

/** The sign of a tour's sync state in the list, see `syncBadge`. */
export const SYNC_ICONS = {
  synced: svg('<path d="M20 6 9 17l-5-5"/>', 14),
  waiting: svg('<path d="m5 12 7-7 7 7"/><path d="M12 19V5"/>', 14),
  incomplete: svg(
    '<path d="M12 13v8l-4-4"/><path d="m12 21 4-4"/><path d="M4.393 15.269A7 7 0 1 1 15.71 8h1.79a4.5 4.5 0 0 1 2.436 8.284"/>',
    14,
  ),
  error: svg('<circle cx="12" cy="12" r="10"/><path d="M12 8v4"/><path d="M12 16h.01"/>', 14),
};
