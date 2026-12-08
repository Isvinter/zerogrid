// Pure display logic of Base's new views. No runtime imports and no enums, so
// Node can run it directly (type stripping) in the tests.

export const SIDEBAR_DEFAULT = 340;
export const SIDEBAR_MIN = 280;

/**
 * Whole pixels, at least SIDEBAR_MIN, at most half the window (but never below
 * the minimum). A window without a usable width gives the minimum.
 */
export function clampSidebar(wanted: number, windowWidth: number): number {
  if (!Number.isFinite(windowWidth) || windowWidth <= 0) return SIDEBAR_MIN;
  const w = Number.isFinite(wanted) ? wanted : SIDEBAR_DEFAULT;
  const max = Math.max(SIDEBAR_MIN, Math.floor(windowWidth / 2));
  return Math.min(max, Math.max(SIDEBAR_MIN, Math.round(w)));
}

/**
 * The wish after a key on the sidebar's grip: `Home` the default, an arrow
 * the width shown moved by `step`. Never below the minimum, but it may be
 * wider than this window allows, for a wider one; clampSidebar shows it.
 * `null`: not a key of the grip.
 */
export function sidebarKeyWish(key: string, shown: number, step: number): number | null {
  if (key === "Home") return SIDEBAR_DEFAULT;
  if (key !== "ArrowLeft" && key !== "ArrowRight") return null;
  return Math.max(SIDEBAR_MIN, Math.round(shown + (key === "ArrowLeft" ? -step : step)));
}

/** The saved wish; clamping to the current window is left to clampSidebar. */
export function parseSidebar(saved: string | null): number {
  if (saved === null || saved.trim() === "") return SIDEBAR_DEFAULT;
  const n = Number(saved);
  return Number.isFinite(n) && n > 0 ? n : SIDEBAR_DEFAULT;
}

export type RegionAction =
  | "show"
  | "download"
  | "update"
  | "build"
  | "rebuild"
  | "publish"
  | "publish_update"
  | "hide"
  | "unhide"
  | "unpublish"
  | "delete"
  | "cancel_build"
  | "cancel_download"
  | "cancel_publish";

export type RegionMark =
  | "update_available"
  | "hidden"
  | "server_older"
  | "server_newer"
  | "on_server"
  | "only_here"
  | "not_built"
  | "available";

/** none: no server address; unknown: server does not answer; busy: uploading or waiting. */
export type ServerState =
  | "none"
  | "unknown"
  | "not_published"
  | "current"
  | "server_older"
  | "server_newer"
  | "busy";

export interface RegionRowInput {
  // Mirrors RegionInfo["state"] in api.ts.
  state: "not_built" | "available" | "downloading" | "installed" | "update_available";
  enabled: boolean;
  buildable: boolean;
  hasFiles: boolean;
  building: boolean;
  server: ServerState;
}

export interface RegionRowView {
  mark: RegionMark | null;
  inRow: RegionAction | null;
  primary: RegionAction | null;
  actions: RegionAction[];
  menu: RegionAction[];
}

const MAX_ACTIONS = 2;

function markOf(i: RegionRowInput): RegionMark | null {
  const busy = i.building || i.state === "downloading";
  const installed = i.state === "installed" || i.state === "update_available";
  // While busy the row shows progress, so only "hidden" may still show.
  if (busy) return !i.enabled ? "hidden" : null;
  if (i.state === "not_built") return "not_built";
  if (i.state === "available") return "available";
  if (i.state === "update_available") return "update_available";
  if (installed && !i.enabled) return "hidden";
  switch (i.server) {
    case "server_older":
      return "server_older";
    case "server_newer":
      return "server_newer";
    case "current":
      return "on_server";
    case "not_published":
      return "only_here";
    default:
      return null;
  }
}

function serverAction(i: RegionRowInput): RegionAction | null {
  if (!i.hasFiles) return null;
  switch (i.server) {
    case "not_published":
    case "unknown":
    case "server_newer":
      return "publish";
    case "server_older":
      return "publish_update";
    default:
      return null;
  }
}

export function regionRow(i: RegionRowInput): RegionRowView {
  const mark = markOf(i);
  const none = { inRow: null, primary: null, actions: [], menu: [] };
  if (i.building) return { mark, ...none, inRow: "cancel_build" };
  if (i.state === "downloading") return { mark, ...none, inRow: "cancel_download" };
  if (i.state === "not_built") return { mark, ...none, primary: "build", menu: ["delete"] };
  if (i.state === "available") return { mark, ...none, primary: "download" };

  const toggle: RegionAction = i.enabled ? "hide" : "unhide";
  const update = i.state === "update_available";
  if (i.server === "busy") {
    return {
      mark,
      inRow: "cancel_publish",
      primary: "show",
      actions: [],
      menu: [toggle],
    };
  }

  const further: RegionAction[] = [];
  if (update) further.push("show");
  const server = serverAction(i);
  if (server) further.push(server);
  if (i.buildable) further.push("rebuild");

  const menu: RegionAction[] = [...further.slice(MAX_ACTIONS), toggle];
  if (i.server === "current") menu.push("unpublish");
  menu.push("delete");
  return {
    mark,
    inRow: null,
    primary: update ? "update" : "show",
    actions: further.slice(0, MAX_ACTIONS),
    menu,
  };
}
