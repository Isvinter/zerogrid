/**
 * The overviews of "Einstellungen" and "Karten": rows only, each showing its
 * state and opening its own page. "Einstellungen": "Konto" and "Verbindungen"
 * at the top, in the same place as in Trail and Sky, then "Körperdaten" (only
 * without an account: with one they are on "Konto"), "Spracherkennung",
 * "Kreativ", "Fotoordner", "Personen", "Erweitert" and "Über ZeroGrid"; between them the one
 * switch that stands here by itself, for the pictures of messages. "Karten": "Meine Karten",
 * "Neue Karte bauen" and "Lufträume".
 */
import { messages } from "./api";
import { MAPS_ICONS, SETTINGS_ICONS } from "./icons";
import { t } from "./i18n";

const $ = <T extends HTMLElement>(id: string): T => document.getElementById(id) as T;

/** The state of one connection, as its card and the overview show it. */
export interface ConnectionState {
  state: "on" | "off" | "error";
  text: string;
}

/** The pages behind the rows, in their order. */
const PAGES = ["account", "connections", "body", "speech", "creative-models", "folders", "people", "advanced", "about"] as const;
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

  /** The row "Körperdaten": shown only without an account, with the state of the body data. */
  setBody(shown: boolean, text: string): void {
    $("settings-body").hidden = !shown;
    $("settings-body-value").textContent = text;
  }

  /** Whether speech recognition can run, or what it lacks. */
  setSpeech(text: string): void {
    $("settings-speech-value").textContent = text;
  }

  /** Whether models can help with the books. */
  setCreative(text: string): void {
    $("settings-creative-models-value").textContent = text;
  }

  /** How many photo folders there are, or that one is being read. */
  setFolders(text: string): void {
    $("settings-folders-value").textContent = text;
  }

  /** Whether Base looks for faces. */
  setPeople(text: string): void {
    $("settings-people-value").textContent = text;
  }

  /** What "Erweitert" holds, or the recording that runs there. */
  setAdvanced(text: string): void {
    $("settings-advanced-value").textContent = text;
  }
}

/**
 * "Bilder in voller Auflösung senden", a setting of this computer: read when
 * "Einstellungen" comes into sight, stored at once. Locked until it is stored:
 * it decides whether the place of a photo goes out.
 */
export class PictureSetting {
  private readonly box = $<HTMLInputElement>("messages-full-images");
  /** Counts reads and changes: an older read does not undo a newer change. */
  private run = 0;
  private storing = false;

  constructor(private readonly showError: (error: unknown) => void) {
    this.box.addEventListener("change", () => void this.store());
  }

  async refresh(): Promise<void> {
    // What is being stored is newer than what would be read.
    if (this.storing) return;
    const run = ++this.run;
    try {
      const on = await messages.fullPictures();
      if (run === this.run) this.box.checked = on;
    } catch (e) {
      if (run === this.run) this.showError(e);
    }
  }

  private async store(): Promise<void> {
    this.run++;
    const on = this.box.checked;
    const focused = document.activeElement === this.box;
    let stored = false;
    this.storing = true;
    this.box.disabled = true;
    try {
      await messages.setFullPictures(on);
      stored = true;
    } catch (e) {
      this.showError(e);
      // What is stored counts, not what was clicked.
      this.box.checked = !on;
    } finally {
      this.storing = false;
      this.box.disabled = false;
      if (focused && document.activeElement === document.body) this.box.focus({ preventScroll: true });
    }
    if (!stored) await this.refresh();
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
