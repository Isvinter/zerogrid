/**
 * The overviews of "Einstellungen" and "Karten": rows only, each showing its
 * state and opening its own page. "Einstellungen": "Konto" and "Verbindungen"
 * at the top, in the same place as in Trail and Sky, then "Spracherkennung",
 * "Erweitert" and "Über ZeroGrid". "Karten": "Meine Karten", "Neue Karte
 * bauen" and "Lufträume".
 */
import { MAPS_ICONS, SETTINGS_ICONS } from "./icons";
import { t } from "./i18n";

const $ = <T extends HTMLElement>(id: string): T => document.getElementById(id) as T;

/** The state of one connection, as its card and the overview show it. */
export interface ConnectionState {
  state: "on" | "off" | "error";
  text: string;
}

/** The pages behind the rows, in their order. */
const PAGES = ["account", "connections", "speech", "advanced", "about"] as const;
export type SettingsPage = (typeof PAGES)[number];

export interface SettingsHost {
  open(section: SettingsPage): void;
}

export class SettingsOverview {
  constructor(host: SettingsHost) {
    for (const page of PAGES) {
      $(`settings-${page}-icon`).innerHTML = SETTINGS_ICONS[page];
      $(`settings-${page}`).addEventListener("click", () => host.open(page));
    }
    this.setAccount("");
    this.setConnections({ state: "off", text: "" }, { state: "off", text: "" });
  }

  /** Who is signed in, as "Konto" says it; empty: nobody. */
  setAccount(text: string): void {
    $("settings-account-value").textContent = text === "" ? t("settings.account.none") : text;
  }

  /** The two connections in one line: a filled dot for one that stands. */
  setConnections(server: ConnectionState, share: ConnectionState): void {
    const dot = (connection: ConnectionState) => (connection.state === "on" ? "●" : "○");
    $("settings-connections-value").textContent =
      `${dot(server)} ${t("settings.connections.server")}   ${dot(share)} ${t("settings.connections.share")}`;
  }

  /** Whether speech recognition can run, or what it lacks. */
  setSpeech(text: string): void {
    $("settings-speech-value").textContent = text;
  }

  /** What "Erweitert" holds, or the recording that runs there. */
  setAdvanced(text: string): void {
    $("settings-advanced-value").textContent = text;
  }
}

/** The pages behind the rows of "Karten", in their order. */
const MAPS_PAGES = ["regions", "build", "airspace"] as const;
type MapsRow = (typeof MAPS_PAGES)[number];
export type MapsPage = `maps-${MapsRow}`;

export interface MapsHost {
  open(section: MapsPage): void;
}

export class MapsOverview {
  constructor(host: MapsHost) {
    for (const page of MAPS_PAGES) {
      $(`maps-row-${page}-icon`).innerHTML = MAPS_ICONS[page];
      $(`maps-row-${page}`).addEventListener("click", () => host.open(`maps-${page}`));
    }
  }

  /** The value under the title of a row, e.g. "4 Regionen · 5,7 GB". */
  set(row: MapsRow, text: string): void {
    $(`maps-row-${row}-value`).textContent = text;
  }
}
