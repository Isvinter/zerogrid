/**
 * The top of "Einstellungen": the rows "Konto" and "Verbindungen", in the same
 * place as in Trail and Sky. Each row shows its state and opens its own section.
 */
import { SETTINGS_ICONS } from "./icons";
import { t } from "./i18n";

const $ = <T extends HTMLElement>(id: string): T => document.getElementById(id) as T;

/** The state of one connection, as its card and the overview show it. */
export interface ConnectionState {
  state: "on" | "off" | "error";
  text: string;
}

export interface SettingsHost {
  open(section: "account" | "connections"): void;
  /** Back to the overview, from one of its sections. */
  back(): void;
}

export class SettingsOverview {
  constructor(host: SettingsHost) {
    $("settings-account-icon").innerHTML = SETTINGS_ICONS.account;
    $("settings-connections-icon").innerHTML = SETTINGS_ICONS.connections;
    $("settings-account").addEventListener("click", () => host.open("account"));
    $("settings-connections").addEventListener("click", () => host.open("connections"));
    $("connections-back").addEventListener("click", () => host.back());
    $("account-section-back").addEventListener("click", () => host.back());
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
}
